//! 内置 KDE Connect 协议实现（Phase 1 最小链路验证）。
//!
//! 当前实现目标：UDP 发现、明文 identity 交换、自签证书 TLS 双向认证、
//! 设备配对、通知/剪贴板接收、双向文件传输。最终会并入 MD3 Notify 主体。

#![allow(dead_code)]

pub mod crypto;

use crypto::{
    Identity, TlsClientStream, TlsServerStream, certificate_common_name, load_or_generate_identity,
    make_client_config, make_server_config,
};
use if_addrs::IfAddr;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::process::{Child, Command as ProcessCommand, Stdio};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PROTOCOL_VERSION: u8 = 8;
const UDP_PORT: u16 = 1716;
const MIN_TCP_PORT: u16 = 1716;
const MAX_TCP_PORT: u16 = 1764;
const MAX_LINE_BYTES: usize = 256 * 1024;

const CAPABILITIES_IN_BASE: &[&str] = &[
    "kdeconnect.ping",
    "kdeconnect.notification",
    "kdeconnect.notification.request",
    "kdeconnect.clipboard",
    "kdeconnect.clipboard.connect",
    "kdeconnect.share.request",
    "kdeconnect.share.request.update",
];

const CAPABILITIES_OUT_BASE: &[&str] = &[
    "kdeconnect.ping",
    "kdeconnect.notification.request",
    "kdeconnect.notification.action",
    "kdeconnect.notification.reply",
    "kdeconnect.clipboard",
    "kdeconnect.clipboard.connect",
    "kdeconnect.share.request",
    "kdeconnect.share.request.update",
];

/// 动态能力列表：只有开启远程命令（RunCommand）开关时才向手机广播对应能力，
/// 否则手机端 KDE Connect 会显示「此设备没有启用运行命令插件」。
fn capabilities_in(runcommand_enabled: bool) -> Vec<&'static str> {
    let mut caps = CAPABILITIES_IN_BASE.to_vec();
    if runcommand_enabled {
        caps.push("kdeconnect.runcommand.request");
    }
    caps
}

fn capabilities_out(runcommand_enabled: bool) -> Vec<&'static str> {
    let mut caps = CAPABILITIES_OUT_BASE.to_vec();
    if runcommand_enabled {
        caps.push("kdeconnect.runcommand");
        caps.push("kdeconnect.runcommand.output");
    }
    caps
}

/// 电脑端允许手机 KDE Connect「运行命令」插件触发的预定义命令。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct RunCommandEntry {
    pub key: String,
    pub name: String,
    pub command: String,
}

#[derive(Debug, Clone)]
pub struct ProbeOptions {
    pub data_dir: PathBuf,
    pub device_name: String,
    pub auto_accept: bool,
    pub auto_pair: bool,
    /// 接收手机文件时的保存目录；None 使用 `<data_dir>/received`
    pub receive_dir: Option<PathBuf>,
    /// 是否向手机开放 RunCommand 远程命令插件（默认关闭）
    pub runcommand_enabled: bool,
    /// 允许手机触发的预定义命令；仅按 key 匹配，不接受手机端任意命令
    pub runcommand_commands: Vec<RunCommandEntry>,
}

/// 内置 KDE Connect 服务向 MD3 Notify 主程序投递的事件。
#[derive(Debug, Clone)]
pub enum KdeEvent {
    Status(String),
    Notification {
        device_id: String,
        app_name: String,
        title: String,
        text: String,
        id: String,
        actions: Vec<String>,
        request_reply_id: Option<String>,
    },
    NotificationCancel {
        device_id: String,
        id: String,
    },
    Share {
        device_id: String,
        text: String,
        url: String,
    },
    Clipboard {
        content: String,
        connect: bool,
    },
    FileReceived {
        filename: String,
        path: PathBuf,
    },
    FileSendResult {
        filename: String,
        path: PathBuf,
        result: Result<(), String>,
    },
    FileSendProgress {
        filename: String,
        sent: u64,
        total: u64,
    },
    PairingRequest {
        device_id: String,
        device_name: String,
    },
    Connected {
        device_id: String,
        device_name: String,
        paired: bool,
    },
    Disconnected {
        device_id: String,
    },
}

#[derive(Debug, Clone)]
struct PeerInfo {
    device_name: Option<String>,
    device_type: Option<String>,
    address: IpAddr,
    tcp_port: u16,
    last_seen: u64,
    paired: bool,
    connected: bool,
    cert_der: Option<Vec<u8>>,
}

struct Shared {
    opts: ProbeOptions,
    identity: Identity,
    tcp_port: u16,
    devices: HashMap<String, PeerInfo>,
    connections: HashMap<String, (u64, Sender<String>)>,
    conn_seq: u64,
    trusted: HashMap<String, Vec<u8>>,
    pending_pair: HashMap<String, (u64, u64)>, // device_id -> (request timestamp, received at unix secs)
    pair_requested_at: HashMap<String, u64>,
    connecting: HashMap<String, u64>,
    /// 正在执行的远程命令：id -> 取消标志（收到 stop 时置 true）
    runcommand_cancels: HashMap<u32, Arc<AtomicBool>>,
    runcommand_next_id: u32,
    events: Option<Sender<KdeEvent>>,
    running: Arc<AtomicBool>,
}

struct Logger {
    file: Mutex<File>,
    console: bool,
}

impl Logger {
    fn new(path: &Path, console: bool) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            file: Mutex::new(file),
            console,
        })
    }

    fn log(&self, msg: impl AsRef<str>) {
        let now = chrono::Local::now().format("%H:%M:%S");
        let line = format!("[{now}] {}", msg.as_ref());
        if self.console {
            println!("{line}");
        }
        let _ = writeln!(self.file.lock().unwrap(), "{line}");
    }
}

fn emit_event(shared: &Arc<Mutex<Shared>>, event: KdeEvent) {
    let tx = shared.lock().unwrap().events.clone();
    if let Some(tx) = tx {
        let _ = tx.send(event);
    }
}

fn node_running(shared: &Arc<Mutex<Shared>>) -> bool {
    let running = shared.lock().unwrap().running.clone();
    running.load(Ordering::Relaxed)
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn json_u64(value: Option<&Value>) -> Option<u64> {
    match value? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse::<u64>().ok(),
        _ => None,
    }
}

fn trusted_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("trusted")
}

fn load_trusted(data_dir: &Path) -> HashMap<String, Vec<u8>> {
    let mut map = HashMap::new();
    let dir = trusted_dir(data_dir);
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("der") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Ok(bytes) = fs::read(&path) {
                if !bytes.is_empty() {
                    map.insert(id.to_string(), bytes);
                }
            }
        }
    }
    map
}

fn save_trusted(shared: &mut Shared, logger: &Logger, device_id: &str, cert_der: &[u8]) {
    let dir = trusted_dir(&shared.opts.data_dir);
    if let Err(e) = fs::create_dir_all(&dir) {
        logger.log(format!("保存信任证书失败（创建目录）：{e}"));
        return;
    }
    let path = dir.join(format!("{device_id}.der"));
    match fs::write(&path, cert_der) {
        Ok(()) => {
            shared
                .trusted
                .insert(device_id.to_string(), cert_der.to_vec());
            if let Some(peer) = shared.devices.get_mut(device_id) {
                peer.paired = true;
                peer.cert_der = Some(cert_der.to_vec());
            }
            shared.pending_pair.remove(device_id);
            logger.log(format!("已保存信任设备证书：{device_id}"));
        }
        Err(e) => logger.log(format!("保存信任证书失败：{e}")),
    }
}

fn remove_trusted(shared: &mut Shared, logger: &Logger, device_id: &str) {
    shared.trusted.remove(device_id);
    if let Some(peer) = shared.devices.get_mut(device_id) {
        peer.paired = false;
        peer.cert_der = None;
    }
    shared.pending_pair.remove(device_id);
    let path = trusted_dir(&shared.opts.data_dir).join(format!("{device_id}.der"));
    if path.exists() {
        if let Err(e) = fs::remove_file(&path) {
            logger.log(format!("删除信任证书失败：{e}"));
        }
    }
}

fn identity_udp_packet(identity: &Identity, tcp_port: u16) -> Value {
    // Android 版 KDE Connect 的 identity 校验要求 deviceName 非空，UDP 广播也要带上。
    json!({
        "id": 0,
        "type": "kdeconnect.identity",
        "body": {
            "deviceId": identity.device_id,
            "deviceName": identity.device_name,
            "deviceType": "desktop",
            "protocolVersion": PROTOCOL_VERSION,
            "tcpPort": tcp_port,
        }
    })
}

fn identity_connection_packet(identity: &Identity, target_id: &str, runcommand_enabled: bool) -> Value {
    // 明文连接 identity 同样要带 deviceName/deviceType，否则 Android 端
    // isValidIdentityPacket 校验失败会直接关闭 TCP 连接（表现为 TLS 握手 ECONNRESET）。
    json!({
        "id": 0,
        "type": "kdeconnect.identity",
        "body": {
            "deviceId": identity.device_id,
            "deviceName": identity.device_name,
            "deviceType": "desktop",
            "protocolVersion": PROTOCOL_VERSION,
            "targetDeviceId": target_id,
            "targetProtocolVersion": PROTOCOL_VERSION,
            "incomingCapabilities": capabilities_in(runcommand_enabled),
            "outgoingCapabilities": capabilities_out(runcommand_enabled),
        }
    })
}

fn identity_full_packet(identity: &Identity, runcommand_enabled: bool) -> Value {
    json!({
        "id": 0,
        "type": "kdeconnect.identity",
        "body": {
            "deviceId": identity.device_id,
            "protocolVersion": PROTOCOL_VERSION,
            "deviceName": identity.device_name,
            "deviceType": "desktop",
            "incomingCapabilities": capabilities_in(runcommand_enabled),
            "outgoingCapabilities": capabilities_out(runcommand_enabled),
        }
    })
}

fn write_line<W: Write>(writer: &mut W, value: &Value) -> io::Result<()> {
    let mut bytes =
        serde_json::to_vec(value).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    bytes.push(b'\n');
    writer.write_all(&bytes)?;
    writer.flush()
}

fn read_plain_line(stream: &mut TcpStream, timeout: Duration) -> io::Result<Vec<u8>> {
    stream.set_read_timeout(Some(timeout))?;
    let deadline = Instant::now() + timeout;
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "读取明文 identity 超时",
            ));
        }
        match stream.read(&mut byte) {
            Ok(0) => {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "连接过早关闭"));
            }
            Ok(_) => {
                if byte[0] == b'\n' {
                    return Ok(line);
                }
                if byte[0] != b'\r' {
                    line.push(byte[0]);
                }
                if line.len() > MAX_LINE_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "identity 包过大",
                    ));
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
}

fn read_tls_line<S: Read>(stream: &mut S, timeout: Duration) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + timeout;
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        if Instant::now() >= deadline {
            return Err("等待加密 identity 包超时".to_string());
        }
        match stream.read(&mut byte) {
            Ok(0) => return Err("连接过早关闭".to_string()),
            Ok(_) => {
                if byte[0] == b'\n' {
                    return Ok(line);
                }
                if byte[0] != b'\r' {
                    line.push(byte[0]);
                }
                if line.len() > MAX_LINE_BYTES {
                    return Err("加密 identity 包过大".to_string());
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(format!("读取加密 identity 失败：{e}")),
        }
    }
}

fn parse_identity_body(line: &[u8]) -> Result<(String, Value), String> {
    let text = std::str::from_utf8(line).map_err(|_| "identity 不是 UTF-8".to_string())?;
    let value: Value =
        serde_json::from_str(text.trim()).map_err(|e| format!("identity JSON 解析失败：{e}"))?;
    if value.get("type").and_then(Value::as_str) != Some("kdeconnect.identity") {
        return Err("不是 kdeconnect.identity 包".to_string());
    }
    let body = value.get("body").cloned().unwrap_or(Value::Null);
    let device_id = body
        .get("deviceId")
        .and_then(Value::as_str)
        .ok_or_else(|| "identity 缺少 deviceId".to_string())?
        .to_string();
    if device_id.is_empty() {
        return Err("identity 的 deviceId 为空".to_string());
    }
    Ok((device_id, body))
}

fn validate_protocol(body: &Value) -> Result<(), String> {
    let version = json_u64(body.get("protocolVersion")).unwrap_or(0);
    if version < PROTOCOL_VERSION as u64 {
        return Err(format!(
            "协议版本过旧：{version}（需要 >= {PROTOCOL_VERSION}）"
        ));
    }
    Ok(())
}

fn sanitize_device_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '"' | '\'' | ',' | ';' | ':' | '.' | '!' | '?' | '(' | ')' | '[' | ']' | '<' | '>'
            )
        })
        .take(32)
        .collect();
    if cleaned.trim().is_empty() {
        "KDE Device".to_string()
    } else {
        cleaned
    }
}

fn update_peer_identity(
    shared: &mut Shared,
    peer_id: &str,
    body: &Value,
    address: IpAddr,
    tcp_port: u16,
) {
    let name = body
        .get("deviceName")
        .and_then(Value::as_str)
        .map(sanitize_device_name);
    let device_type = body
        .get("deviceType")
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let paired = shared.trusted.contains_key(peer_id);
    let now = unix_secs();
    shared
        .devices
        .entry(peer_id.to_string())
        .and_modify(|p| {
            if name.is_some() {
                p.device_name = name.clone();
            }
            if device_type.is_some() {
                p.device_type = device_type.clone();
            }
            if !address.is_unspecified() {
                p.address = address;
            }
            if tcp_port != 0 {
                p.tcp_port = tcp_port;
            }
            p.last_seen = now;
            p.paired = paired;
        })
        .or_insert_with(|| PeerInfo {
            device_name: name,
            device_type,
            address,
            tcp_port,
            last_seen: now,
            paired,
            connected: false,
            cert_der: shared.trusted.get(peer_id).cloned(),
        });
}

fn log_value_preview(value: &str, max: usize) -> String {
    let clean = value.replace(['\r', '\n'], " ");
    if clean.chars().count() <= max {
        clean
    } else {
        let mut s: String = clean.chars().take(max).collect();
        s.push('…');
        s
    }
}

fn safe_filename(name: &str) -> String {
    let file = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("received_file");
    let cleaned: String = file
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "received_file".to_string()
    } else {
        cleaned
    }
}

fn unique_dest(dir: &Path, filename: &str) -> PathBuf {
    let path = dir.join(filename);
    if !path.exists() {
        return path;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for i in 1..10000 {
        let candidate = dir.join(format!("{stem}_{i}{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}_copy{ext}"))
}

fn spawn_receive_payload(
    peer_id: String,
    peer_cert_der: Vec<u8>,
    peer_ip: IpAddr,
    port: u16,
    size: u64,
    filename: String,
    shared: Arc<Mutex<Shared>>,
    logger: Arc<Logger>,
) {
    thread::spawn(move || {
        let (downloads, identity) = {
            let st = shared.lock().unwrap();
            (
                st.opts
                    .receive_dir
                    .clone()
                    .unwrap_or_else(|| st.opts.data_dir.join("received")),
                st.identity.clone(),
            )
        };
        if let Err(e) = fs::create_dir_all(&downloads) {
            logger.log(format!("创建接收目录失败：{e}"));
            return;
        }
        let filename = safe_filename(&filename);
        let dest = unique_dest(&downloads, &filename);
        logger.log(format!(
            "开始接收文件：{}（{} 字节，来自 {}:{}）",
            filename, size, peer_ip, port
        ));
        let addr = SocketAddr::new(peer_ip, port);
        let tcp = match TcpStream::connect_timeout(&addr, Duration::from_secs(5)) {
            Ok(s) => s,
            Err(e) => {
                logger.log(format!("连接文件载荷端口失败：{e}"));
                return;
            }
        };
        let _ = tcp.set_nodelay(true);
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(30)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(30)));
        let config = make_client_config(
            &identity.cert_der,
            &identity.key_der,
            Some(peer_cert_der.clone()),
        );
        let server_name = match rustls::pki_types::ServerName::try_from(peer_id.clone()) {
            Ok(n) => n,
            Err(e) => {
                logger.log(format!("文件载荷 TLS 名称无效：{e}"));
                return;
            }
        };
        let conn = match rustls::ClientConnection::new(Arc::new(config), server_name) {
            Ok(c) => c,
            Err(e) => {
                logger.log(format!("创建文件载荷 TLS 客户端失败：{e}"));
                return;
            }
        };
        let mut tls = TlsClientStream::new(conn, tcp);
        if let Err(e) = tls.conn.complete_io(&mut tls.sock) {
            logger.log(format!("文件载荷 TLS 握手失败：{e}"));
            return;
        }
        let peer_cert = tls
            .conn
            .peer_certificates()
            .and_then(|certs| certs.first())
            .map(|c| c.as_ref().to_vec());
        if peer_cert.as_deref() != Some(peer_cert_der.as_slice()) {
            logger.log("文件载荷服务端证书与已配对设备不一致，已中止");
            return;
        }
        let mut file = match File::create(&dest) {
            Ok(f) => f,
            Err(e) => {
                logger.log(format!("创建接收文件失败：{e}"));
                return;
            }
        };
        let mut remaining = size;
        let mut buf = [0u8; 64 * 1024];
        let mut last_log = Instant::now();
        let mut received = 0u64;
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            match tls.read(&mut buf[..want]) {
                Ok(0) => {
                    logger.log(format!(
                        "接收中断：{} 提前关闭（已收 {}/{} 字节）",
                        filename, received, size
                    ));
                    let _ = fs::remove_file(&dest);
                    return;
                }
                Ok(n) => {
                    if let Err(e) = file.write_all(&buf[..n]) {
                        logger.log(format!("写入接收文件失败：{e}"));
                        return;
                    }
                    remaining -= n as u64;
                    received += n as u64;
                    if last_log.elapsed() >= Duration::from_secs(2) {
                        last_log = Instant::now();
                        let pct = if size > 0 { received * 100 / size } else { 100 };
                        logger.log(format!(
                            "接收文件 {}：{pct}%（{received}/{size}）",
                            filename
                        ));
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    logger.log(format!("接收文件超时：{filename}（{received}/{size}）"));
                    let _ = fs::remove_file(&dest);
                    return;
                }
                Err(e) => {
                    logger.log(format!("接收文件失败：{e}"));
                    let _ = fs::remove_file(&dest);
                    return;
                }
            }
        }
        let _ = file.flush();
        logger.log(format!(
            "文件接收完成：{}（{} 字节）→ {}",
            filename,
            received,
            dest.display()
        ));
        emit_event(
            &shared,
            KdeEvent::FileReceived {
                filename: filename.clone(),
                path: dest.clone(),
            },
        );
    });
}

fn start_send_file(
    path: &Path,
    shared: &Arc<Mutex<Shared>>,
    logger: &Arc<Logger>,
    target_id: Option<&str>,
) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("读取文件信息失败：{e}"))?;
    if !meta.is_file() {
        return Err("不是普通文件".to_string());
    }
    let size = meta.len();
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无法获取文件名".to_string())?
        .to_string();
    let listener =
        TcpListener::bind(("0.0.0.0", 0)).map_err(|e| format!("监听载荷端口失败：{e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("读取载荷端口失败：{e}"))?
        .port();
    let (peer_id, sender, peer_cert_der, identity) = {
        let shared = shared.lock().unwrap();
        let chosen = if let Some(target) = target_id.filter(|t| !t.trim().is_empty()) {
            let target = target.trim();
            let found = shared.devices.iter().find(|(id, p)| {
                id.as_str() == target
                    && p.connected
                    && p.paired
                    && shared.connections.contains_key(*id)
            });
            if found.is_none() {
                return Err(format!("指定的发送设备未连接：{target}"));
            }
            found
        } else {
            shared
                .devices
                .iter()
                .find(|(id, p)| p.connected && p.paired && shared.connections.contains_key(*id))
                .or_else(|| {
                    shared
                        .devices
                        .iter()
                        .find(|(id, p)| p.connected && shared.connections.contains_key(*id))
                })
        };
        let Some((id, peer)) = chosen else {
            return Err("没有已连接的设备".to_string());
        };
        let Some((_, tx)) = shared.connections.get(id) else {
            return Err("设备连接已失效".to_string());
        };
        let Some(cert) = peer.cert_der.clone() else {
            return Err("缺少对端证书，无法建立文件载荷 TLS 连接".to_string());
        };
        (id.clone(), tx.clone(), cert, shared.identity.clone())
    };
    let packet = json!({
        "id": 0,
        "type": "kdeconnect.share.request",
        "body": { "filename": file_name },
        "payloadSize": size,
        "payloadTransferInfo": { "port": port }
    });
    sender
        .send(packet.to_string())
        .map_err(|_| "连接已断开，无法发送文件请求".to_string())?;
    logger.log(format!(
        "已向 {} 发送文件请求：{}（{} 字节），等待手机连接载荷端口 {}…",
        peer_id, file_name, size, port
    ));
    let path = path.to_path_buf();
    let path_for_event = path.clone();
    let file_name_for_event = file_name.clone();
    let logger_thread = Arc::clone(logger);
    let shared_thread = Arc::clone(shared);
    thread::spawn(move || {
        let result: Result<(), String> = (|| {
            // 给手机 30 秒连接载荷端口；std 无 accept 超时，借助 set_nonblocking 轮询。
            listener
                .set_nonblocking(true)
                .map_err(|e| format!("设置非阻塞失败：{e}"))?;
            let deadline = Instant::now() + Duration::from_secs(30);
            let (stream, _addr) = loop {
                match listener.accept() {
                    Ok(v) => break v,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        if Instant::now() >= deadline {
                            return Err("等待手机连接载荷端口超时".to_string());
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                    Err(e) => return Err(format!("accept 失败：{e}")),
                }
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
            let config = make_server_config(
                &identity.cert_der,
                &identity.key_der,
                Some(peer_cert_der.clone()),
            );
            let conn = rustls::ServerConnection::new(Arc::new(config))
                .map_err(|e| format!("创建载荷 TLS 服务端失败：{e}"))?;
            let mut tls = TlsServerStream::new(conn, stream);
            tls.conn
                .complete_io(&mut tls.sock)
                .map_err(|e| format!("载荷 TLS 握手失败：{e}"))?;
            let client_cert = tls
                .conn
                .peer_certificates()
                .and_then(|certs| certs.first())
                .map(|c| c.as_ref().to_vec());
            if client_cert.as_deref() != Some(peer_cert_der.as_slice()) {
                return Err("客户端证书与已配对设备不一致".to_string());
            }
            let mut file = File::open(&path).map_err(|e| format!("打开文件失败：{e}"))?;
            logger_thread.log(format!(
                "手机已连接载荷端口，开始发送 {file_name}（{size} 字节）"
            ));
            let mut buf = [0u8; 64 * 1024];
            let mut sent = 0u64;
            let mut last_log = Instant::now();
            loop {
                let n = match file.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) => return Err(format!("读取发送文件失败：{e}")),
                };
                tls.write_all(&buf[..n])
                    .map_err(|e| format!("发送文件失败：{e}"))?;
                sent += n as u64;
                if last_log.elapsed() >= Duration::from_secs(2) {
                    last_log = Instant::now();
                    let pct = if size > 0 { sent * 100 / size } else { 100 };
                    logger_thread.log(format!("发送文件 {file_name}：{pct}%（{sent}/{size}）"));
                    let _ = emit_event(
                        &shared_thread,
                        KdeEvent::FileSendProgress {
                            filename: file_name.clone(),
                            sent,
                            total: size,
                        },
                    );
                }
            }
            let _ = tls.flush();
            logger_thread.log(format!("文件发送完成：{file_name}（{sent} 字节）"));
            Ok(())
        })();
        if let Err(e) = &result {
            logger_thread.log(format!("发送文件失败：{file_name_for_event}：{e}"));
        }
        emit_event(
            &shared_thread,
            KdeEvent::FileSendResult {
                filename: file_name_for_event,
                path: path_for_event,
                result,
            },
        );
    });

    Ok(())
}

fn handle_packet(
    line: &[u8],
    peer_id: &str,
    peer_ip: IpAddr,
    peer_cert_der: &[u8],
    shared: &Arc<Mutex<Shared>>,
    logger: &Arc<Logger>,
) -> Vec<Value> {
    let Ok(text) = std::str::from_utf8(line) else {
        return Vec::new();
    };
    let Ok(packet) = serde_json::from_str::<Value>(text.trim()) else {
        return Vec::new();
    };
    let packet_type = packet.get("type").and_then(Value::as_str).unwrap_or("");
    let body = packet.get("body").cloned().unwrap_or(Value::Null);
    let mut replies = Vec::new();
    match packet_type {
        "kdeconnect.pair" => {
            let pair = body.get("pair").and_then(Value::as_bool).unwrap_or(false);
            let timestamp = json_u64(body.get("timestamp"));
            let mut shared_locked = shared.lock().unwrap();
            update_peer_identity(&mut shared_locked, peer_id, &json!({}), peer_ip, 0);
            if pair {
                if let Some(ts) = timestamp {
                    let now = unix_secs();
                    if now.abs_diff(ts) > 1800 {
                        logger.log("收到配对请求，但时间戳偏差超过 30 分钟，已忽略");
                        return replies;
                    }
                    if shared_locked.opts.auto_accept {
                        save_trusted(&mut shared_locked, logger, peer_id, peer_cert_der);
                        if let Some(peer) = shared_locked.devices.get_mut(peer_id) {
                            peer.paired = true;
                            peer.cert_der = Some(peer_cert_der.to_vec());
                        }
                        logger.log(format!("已自动接受来自 {peer_id} 的配对请求"));
                        let dev_name = shared_locked
                            .devices
                            .get(peer_id)
                            .and_then(|p| p.device_name.clone())
                            .unwrap_or_else(|| peer_id.to_string());
                        let tx = shared_locked.events.clone();
                        let command_list = if shared_locked.opts.runcommand_enabled {
                            Some(runcommand_command_list_packet(
                                &shared_locked.opts.runcommand_commands,
                            ))
                        } else {
                            None
                        };
                        drop(shared_locked);
                        if let Some(tx) = tx {
                            let _ =
                                tx.send(KdeEvent::Status(format!("已自动接受配对：{dev_name}")));
                        }
                        replies.push(json!({
                            "id": 0,
                            "type": "kdeconnect.pair",
                            "body": { "pair": true }
                        }));
                        if let Some(packet) = command_list {
                            replies.push(packet);
                        }
                    } else {
                        shared_locked
                            .pending_pair
                            .insert(peer_id.to_string(), (ts, now));
                        logger.log(format!(
                            "收到来自 {peer_id} 的配对请求；请输入 accept 接受，或 reject 拒绝"
                        ));
                        let dev_name = shared_locked
                            .devices
                            .get(peer_id)
                            .and_then(|p| p.device_name.clone())
                            .unwrap_or_else(|| peer_id.to_string());
                        let tx = shared_locked.events.clone();
                        drop(shared_locked);
                        if let Some(tx) = tx {
                            let _ = tx.send(KdeEvent::PairingRequest {
                                device_id: peer_id.to_string(),
                                device_name: dev_name,
                            });
                        }
                    }
                } else {
                    save_trusted(&mut shared_locked, logger, peer_id, peer_cert_der);
                    if let Some(peer) = shared_locked.devices.get_mut(peer_id) {
                        peer.paired = true;
                        peer.cert_der = Some(peer_cert_der.to_vec());
                    }
                    shared_locked.pair_requested_at.remove(peer_id);
                    logger.log(format!("配对成功：{peer_id}"));
                    let dev_name = shared_locked
                        .devices
                        .get(peer_id)
                        .and_then(|p| p.device_name.clone())
                        .unwrap_or_else(|| peer_id.to_string());
                    let tx = shared_locked.events.clone();
                    let command_list = if shared_locked.opts.runcommand_enabled {
                        Some(runcommand_command_list_packet(
                            &shared_locked.opts.runcommand_commands,
                        ))
                    } else {
                        None
                    };
                    drop(shared_locked);
                    if let Some(tx) = tx {
                        let _ = tx.send(KdeEvent::Status(format!("配对成功：{dev_name}")));
                    }
                    if let Some(packet) = command_list {
                        replies.push(packet);
                    }
                }
            } else {
                if shared_locked.trusted.contains_key(peer_id) {
                    remove_trusted(&mut shared_locked, logger, peer_id);
                    logger.log(format!("已取消与 {peer_id} 的配对"));
                } else {
                    shared_locked.pair_requested_at.remove(peer_id);
                    logger.log(format!("{peer_id} 拒绝了配对请求"));
                }
            }
        }
        "kdeconnect.ping" => {
            let msg = body.get("message").and_then(Value::as_str).unwrap_or("");
            logger.log(format!(
                "收到 PING（来自 {peer_id}）：{}",
                log_value_preview(msg, 120)
            ));
        }
        "kdeconnect.clipboard" | "kdeconnect.clipboard.connect" => {
            let content = body.get("content").and_then(Value::as_str).unwrap_or("");
            logger.log(format!(
                "收到{}剪贴板（来自 {peer_id}）：{}",
                if packet_type.ends_with("connect") {
                    "连接同步"
                } else {
                    ""
                },
                log_value_preview(content, 200)
            ));
            emit_event(
                shared,
                KdeEvent::Clipboard {
                    content: content.to_string(),
                    connect: packet_type.ends_with("connect"),
                },
            );
            let shared = shared.lock().unwrap();
            let path = shared.opts.data_dir.join("last_clipboard.txt");
            let _ = fs::write(path, content);
        }
        "kdeconnect.notification" => {
            let id = body.get("id").and_then(Value::as_str).unwrap_or("?");
            let cancel = body
                .get("isCancel")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let app = body.get("appName").and_then(Value::as_str).unwrap_or("");
            let title = body.get("title").and_then(Value::as_str).unwrap_or("");
            let text = body.get("text").and_then(Value::as_str).unwrap_or("");
            if cancel {
                logger.log(format!("通知已取消（来自 {peer_id}）：id={id} app={app}"));
                emit_event(
                    shared,
                    KdeEvent::NotificationCancel {
                        device_id: peer_id.to_string(),
                        id: id.to_string(),
                    },
                );
            } else {
                let action_list: Vec<String> = body
                    .get("actions")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(ToString::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                let request_reply_id = body
                    .get("requestReplyId")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string);
                let actions = action_list.join(" | ");
                logger.log(format!(
                    "收到通知（来自 {peer_id}）app={app} title={} text={} id={id}{}{}",
                    log_value_preview(title, 60),
                    log_value_preview(text, 160),
                    if actions.is_empty() {
                        String::new()
                    } else {
                        format!(" actions=[{actions}]")
                    },
                    if request_reply_id.is_some() {
                        " 可回复"
                    } else {
                        ""
                    }
                ));
                emit_event(
                    shared,
                    KdeEvent::Notification {
                        device_id: peer_id.to_string(),
                        app_name: app.to_string(),
                        title: title.to_string(),
                        text: text.to_string(),
                        id: id.to_string(),
                        actions: action_list,
                        request_reply_id,
                    },
                );
            }
        }
        "kdeconnect.share.request" => {
            let filename = body
                .get("filename")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let text = body.get("text").and_then(Value::as_str).unwrap_or("");
            let url = body.get("url").and_then(Value::as_str).unwrap_or("");
            let payload_size = json_u64(packet.get("payloadSize")).unwrap_or(0);
            let transfer_port = json_u64(
                packet
                    .get("payloadTransferInfo")
                    .or_else(|| packet.get("payloadInfo"))
                    .and_then(|v| v.get("port")),
            )
            .unwrap_or(0) as u16;
            if !filename.is_empty() && payload_size > 0 && transfer_port != 0 {
                spawn_receive_payload(
                    peer_id.to_string(),
                    peer_cert_der.to_vec(),
                    peer_ip,
                    transfer_port,
                    payload_size,
                    filename,
                    Arc::clone(shared),
                    Arc::clone(logger),
                );
            } else if !text.is_empty() || !url.is_empty() {
                if !text.is_empty() {
                    logger.log(format!(
                        "收到共享文本（来自 {peer_id}）：{}",
                        log_value_preview(text, 200)
                    ));
                } else {
                    logger.log(format!(
                        "收到共享链接（来自 {peer_id}）：{}",
                        log_value_preview(url, 200)
                    ));
                }
                emit_event(
                    shared,
                    KdeEvent::Share {
                        device_id: peer_id.to_string(),
                        text: text.to_string(),
                        url: url.to_string(),
                    },
                );
            } else if !filename.is_empty() {
                logger.log(format!(
                    "收到文件请求（来自 {peer_id}）：{filename}，但缺少 payload 信息（size={payload_size}, port={transfer_port}）"
                ));
            }
        }
        "kdeconnect.share.request.update" => {
            logger.log(format!(
                "收到文件传输更新（来自 {peer_id}）：{}",
                log_value_preview(&body.to_string(), 160)
            ));
        }
        "kdeconnect.notification.request" => {
            logger.log(format!(
                "收到通知请求（来自 {peer_id}），当前探测版暂不转发本机通知"
            ));
        }
        "kdeconnect.runcommand.request" => {
            handle_runcommand_request(&body, peer_id, shared, logger, &mut replies);
        }
        _ => {}
    }
    replies
}


fn runcommand_command_list_packet(commands: &[RunCommandEntry]) -> Value {
    let mut map = serde_json::Map::new();
    for entry in commands {
        let key = entry.key.trim();
        let command = entry.command.trim();
        if key.is_empty() || command.is_empty() {
            continue;
        }
        map.insert(
            key.to_string(),
            json!({
                "name": entry.name.trim(),
                "command": command,
            }),
        );
    }
    let command_list = Value::Object(map).to_string();
    json!({
        "id": 0,
        "type": "kdeconnect.runcommand",
        "body": {
            "commandList": command_list,
            "canAddCommand": false,
        }
    })
}

fn send_packet_to_peer(shared: &Arc<Mutex<Shared>>, peer_id: &str, packet: &Value) -> bool {
    let tx = {
        let st = shared.lock().unwrap();
        st.connections.get(peer_id).map(|(_, tx)| tx.clone())
    };
    match tx {
        Some(tx) => tx.send(packet.to_string()).is_ok(),
        None => false,
    }
}

fn spawn_runcommand_process(command: &str) -> io::Result<Child> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        ProcessCommand::new("cmd.exe")
            .args(["/D", "/S", "/C", command])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
    }
    #[cfg(not(windows))]
    {
        ProcessCommand::new("sh")
            .args(["-c", command])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    }
}

fn send_runcommand_output(
    shared: &Arc<Mutex<Shared>>,
    peer_id: &str,
    id: u32,
    is_stderr: bool,
    batch: &mut Vec<String>,
) {
    if batch.is_empty() {
        return;
    }
    let lines = std::mem::take(batch);
    let (stdout, stderr) = if is_stderr {
        (Vec::new(), lines)
    } else {
        (lines, Vec::new())
    };
    let packet = json!({
        "id": 0,
        "type": "kdeconnect.runcommand.output",
        "body": {
            "commandOutput": true,
            "stdout": stdout,
            "stderr": stderr,
            "id": id,
        }
    });
    let _ = send_packet_to_peer(shared, peer_id, &packet);
}

fn spawn_runcommand_reader<R: Read + Send + 'static>(
    reader: R,
    is_stderr: bool,
    id: u32,
    peer_id: String,
    shared: Arc<Mutex<Shared>>,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut raw = Vec::new();
        let mut batch: Vec<String> = Vec::new();
        loop {
            raw.clear();
            match reader.read_until(b'\n', &mut raw) {
                Ok(0) => break,
                Ok(_) => {
                    let mut end = raw.len();
                    if end > 0 && raw[end - 1] == b'\n' {
                        end -= 1;
                    }
                    if end > 0 && raw[end - 1] == b'\r' {
                        end -= 1;
                    }
                    batch.push(String::from_utf8_lossy(&raw[..end]).into_owned());
                    if batch.len() >= 5 {
                        send_runcommand_output(&shared, &peer_id, id, is_stderr, &mut batch);
                    }
                }
                Err(_) => break,
            }
        }
        send_runcommand_output(&shared, &peer_id, id, is_stderr, &mut batch);
    })
}

fn start_runcommand(
    entry: &RunCommandEntry,
    peer_id: &str,
    shared: &Arc<Mutex<Shared>>,
    logger: &Arc<Logger>,
    replies: &mut Vec<Value>,
) {
    let id = {
        let mut st = shared.lock().unwrap();
        st.runcommand_next_id = st.runcommand_next_id.wrapping_add(1);
        if st.runcommand_next_id == 0 {
            st.runcommand_next_id = 1;
        }
        st.runcommand_next_id
    };
    replies.push(json!({
        "id": 0,
        "type": "kdeconnect.runcommand.output",
        "body": {
            "commandStarted": true,
            "command": entry.command.clone(),
            "id": id,
        }
    }));
    let mut child = match spawn_runcommand_process(&entry.command) {
        Ok(child) => child,
        Err(err) => {
            logger.log(format!(
                "运行命令启动失败（来自 {peer_id}）：{}：{err}",
                log_value_preview(&entry.command, 120)
            ));
            replies.push(json!({
                "id": 0,
                "type": "kdeconnect.runcommand.output",
                "body": {
                    "commandOutput": true,
                    "stdout": [],
                    "stderr": [format!("无法启动命令：{err}")],
                    "id": id,
                }
            }));
            replies.push(json!({
                "id": 0,
                "type": "kdeconnect.runcommand.output",
                "body": {
                    "commandFinished": true,
                    "success": false,
                    "exitCode": -1,
                    "id": id,
                }
            }));
            return;
        }
    };
    logger.log(format!(
        "手机 {peer_id} 触发运行命令：{}（{}）",
        entry.name.trim(),
        log_value_preview(&entry.command, 120)
    ));
    let cancel = Arc::new(AtomicBool::new(false));
    shared
        .lock()
        .unwrap()
        .runcommand_cancels
        .insert(id, Arc::clone(&cancel));
    let stdout_handle = child.stdout.take().map(|out| {
        spawn_runcommand_reader(out, false, id, peer_id.to_string(), Arc::clone(shared))
    });
    let stderr_handle = child.stderr.take().map(|err| {
        spawn_runcommand_reader(err, true, id, peer_id.to_string(), Arc::clone(shared))
    });
    let shared = Arc::clone(shared);
    let logger = Arc::clone(logger);
    let peer_id = peer_id.to_string();
    let command_preview = log_value_preview(&entry.command, 80);
    thread::spawn(move || {
        let mut kill_sent = false;
        let mut stopped = false;
        let status = loop {
            if !kill_sent && cancel.load(Ordering::Relaxed) {
                kill_sent = true;
                stopped = true;
                let _ = child.kill();
            }
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Err(err) => {
                    logger.log(format!("等待运行命令结束失败：{err}"));
                    break None;
                }
            }
        };
        if let Some(handle) = stdout_handle {
            let _ = handle.join();
        }
        if let Some(handle) = stderr_handle {
            let _ = handle.join();
        }
        shared.lock().unwrap().runcommand_cancels.remove(&id);
        let (success, exit_code) = match status {
            Some(status) => (
                !stopped && status.success(),
                status.code().unwrap_or(if stopped { -1 } else { 1 }),
            ),
            None => (false, -1),
        };
        let packet = json!({
            "id": 0,
            "type": "kdeconnect.runcommand.output",
            "body": {
                "commandFinished": true,
                "success": success,
                "exitCode": exit_code,
                "id": id,
            }
        });
        let _ = send_packet_to_peer(&shared, &peer_id, &packet);
        logger.log(format!(
            "运行命令结束（{peer_id}）：{command_preview}（id={id} success={success} exitCode={exit_code}）"
        ));
    });
}

fn handle_runcommand_request(
    body: &Value,
    peer_id: &str,
    shared: &Arc<Mutex<Shared>>,
    logger: &Arc<Logger>,
    replies: &mut Vec<Value>,
) {
    let (enabled, paired, commands) = {
        let st = shared.lock().unwrap();
        (
            st.opts.runcommand_enabled,
            st.trusted.contains_key(peer_id),
            st.opts.runcommand_commands.clone(),
        )
    };
    if !enabled {
        logger.log(format!("收到运行命令请求（来自 {peer_id}），但电脑端未启用 RunCommand 插件"));
        return;
    }
    if !paired {
        logger.log(format!("收到未配对设备的运行命令请求（来自 {peer_id}），已忽略"));
        return;
    }
    if body
        .get("requestCommandList")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        let count = commands
            .iter()
            .filter(|c| !c.key.trim().is_empty() && !c.command.trim().is_empty())
            .count();
        logger.log(format!("已向 {peer_id} 发送运行命令列表（{count} 条）"));
        replies.push(runcommand_command_list_packet(&commands));
        return;
    }
    if let Some(key) = body
        .get("key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        let Some(entry) = commands
            .iter()
            .find(|entry| entry.key.trim() == key && !entry.command.trim().is_empty())
        else {
            logger.log(format!("收到未配置的运行命令 key（来自 {peer_id}）：{key}"));
            return;
        };
        start_runcommand(entry, peer_id, shared, logger, replies);
        return;
    }
    if body.get("stop").and_then(Value::as_bool).unwrap_or(false) {
        let cancels: Vec<Arc<AtomicBool>> = {
            let st = shared.lock().unwrap();
            st.runcommand_cancels.values().cloned().collect()
        };
        for cancel in &cancels {
            cancel.store(true, Ordering::Relaxed);
        }
        logger.log(format!(
            "收到停止运行命令请求（来自 {peer_id}），已请求终止 {} 个命令",
            cancels.len()
        ));
        return;
    }
    if body.get("setup").and_then(Value::as_bool).unwrap_or(false) {
        logger.log(format!(
            "手机请求打开运行命令设置（来自 {peer_id}）：请在 MD3 Notify 设置 → KDE Connect 中配置命令列表"
        ));
    }
}

fn register_connection(shared: &Arc<Mutex<Shared>>, peer_id: &str, tx: Sender<String>) -> u64 {
    let mut shared = shared.lock().unwrap();
    shared.conn_seq += 1;
    let seq = shared.conn_seq;
    shared.connections.insert(peer_id.to_string(), (seq, tx));
    if let Some(peer) = shared.devices.get_mut(peer_id) {
        peer.connected = true;
    }
    seq
}

fn unregister_connection(shared: &Arc<Mutex<Shared>>, peer_id: &str, seq: u64) {
    let mut shared = shared.lock().unwrap();
    if shared
        .connections
        .get(peer_id)
        .is_some_and(|(current, _)| *current == seq)
    {
        shared.connections.remove(peer_id);
        if let Some(peer) = shared.devices.get_mut(peer_id) {
            peer.connected = false;
        }
    }
}

fn run_link<S: Read + Write>(
    mut stream: S,
    peer_id: String,
    peer_ip: IpAddr,
    peer_cert_der: Vec<u8>,
    shared: Arc<Mutex<Shared>>,
    logger: Arc<Logger>,
) {
    let (tx, rx) = mpsc::channel::<String>();
    let seq = register_connection(&shared, &peer_id, tx.clone());
    {
        let mut st = shared.lock().unwrap();
        let paired = st.trusted.contains_key(&peer_id);
        if let Some(peer) = st.devices.get_mut(&peer_id) {
            peer.connected = true;
            peer.cert_der = Some(peer_cert_der.clone());
            peer.paired = paired;
        }
    }

    let (is_paired, display_name) = {
        let st = shared.lock().unwrap();
        let paired = st.trusted.contains_key(&peer_id);
        let name = st
            .devices
            .get(&peer_id)
            .and_then(|p| p.device_name.clone())
            .unwrap_or_else(|| peer_id.clone());
        (paired, name)
    };
    logger.log(format!(
        "设备已连接：{display_name}（{peer_id}，{peer_ip}）{}",
        if is_paired {
            " [已配对]"
        } else {
            " [未配对]"
        }
    ));
    emit_event(
        &shared,
        KdeEvent::Connected {
            device_id: peer_id.clone(),
            device_name: display_name.clone(),
            paired: is_paired,
        },
    );
    let should_pair = {
        let mut st = shared.lock().unwrap();
        let now = unix_secs();
        if !is_paired && st.opts.auto_pair {
            let recent = st
                .pair_requested_at
                .get(&peer_id)
                .is_some_and(|t| now.saturating_sub(*t) < 20);
            if !recent {
                st.pair_requested_at.insert(peer_id.clone(), now);
                true
            } else {
                false
            }
        } else {
            false
        }
    };
    if should_pair {
        let request = json!({
            "id": 0,
            "type": "kdeconnect.pair",
            "body": { "pair": true, "timestamp": unix_secs() }
        });
        if let Err(e) = write_line(&mut stream, &request) {
            logger.log(format!("发送配对请求失败：{e}"));
        } else {
            logger.log(format!(
                "已向 {peer_id} 发起配对请求，请在手机 KDE Connect 上点击接受"
            ));
        }
    }

    if is_paired {
        let list_packet = {
            let st = shared.lock().unwrap();
            if st.opts.runcommand_enabled {
                Some(runcommand_command_list_packet(&st.opts.runcommand_commands))
            } else {
                None
            }
        };
        if let Some(packet) = list_packet {
            if let Err(e) = write_line(&mut stream, &packet) {
                logger.log(format!("发送运行命令列表失败：{e}"));
            }
        }
    }

    let mut line_buf: Vec<u8> = Vec::new();
    let mut read_buf = [0u8; 8192];
    let disconnect_reason;
    'outer: loop {
        if !node_running(&shared) {
            disconnect_reason = "服务已停止".to_string();
            break;
        }
        loop {
            match rx.try_recv() {
                Ok(line) => {
                    let Ok(value) = serde_json::from_str::<Value>(&line) else {
                        continue;
                    };
                    if let Err(e) = write_line(&mut stream, &value) {
                        disconnect_reason = format!("写入失败：{e}");
                        break 'outer;
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnect_reason = "发送通道关闭".to_string();
                    break 'outer;
                }
            }
        }
        match stream.read(&mut read_buf) {
            Ok(0) => {
                disconnect_reason = "对端关闭连接（EOF）".to_string();
                break;
            }
            Ok(n) => {
                line_buf.extend_from_slice(&read_buf[..n]);
                while let Some(pos) = line_buf.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = line_buf.drain(..=pos).collect();
                    let line = &line[..line.len().saturating_sub(1)];
                    let line = if line.last() == Some(&b'\r') {
                        &line[..line.len() - 1]
                    } else {
                        line
                    };
                    if line.is_empty() {
                        continue;
                    }
                    let replies =
                        handle_packet(line, &peer_id, peer_ip, &peer_cert_der, &shared, &logger);
                    for reply in replies {
                        if let Err(e) = write_line(&mut stream, &reply) {
                            disconnect_reason = format!("发送应答失败：{e}");
                            break 'outer;
                        }
                    }
                }
                if line_buf.len() > MAX_LINE_BYTES * 2 {
                    disconnect_reason = "收到异常长的数据包".to_string();
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => {
                disconnect_reason = format!("读取失败：{e}");
                break;
            }
        }
    }
    unregister_connection(&shared, &peer_id, seq);
    logger.log(format!("设备连接已断开：{peer_id}（{disconnect_reason}）"));
    emit_event(
        &shared,
        KdeEvent::Disconnected {
            device_id: peer_id.clone(),
        },
    );
}

fn verify_peer_cert_id(cert_der: &[u8], peer_id: &str) -> Result<(), String> {
    let cn = certificate_common_name(cert_der).ok_or_else(|| "无法解析对端证书 CN".to_string())?;
    if cn != peer_id {
        return Err(format!(
            "对端证书 CN（{cn}）与 identity 的 deviceId（{peer_id}）不一致"
        ));
    }
    Ok(())
}

fn handle_incoming_connection(
    mut tcp: TcpStream,
    peer_addr: SocketAddr,
    shared: Arc<Mutex<Shared>>,
    logger: Arc<Logger>,
) {
    let plain = match read_plain_line(&mut tcp, Duration::from_secs(5)) {
        Ok(line) => line,
        Err(e) => {
            logger.log(format!("入站连接读取明文 identity 失败：{e}"));
            return;
        }
    };
    let (peer_id, body) = match parse_identity_body(&plain) {
        Ok(v) => v,
        Err(e) => {
            logger.log(format!("入站连接 identity 无效：{e}"));
            return;
        }
    };
    if let Err(e) = validate_protocol(&body) {
        logger.log(format!("入站连接被拒绝：{e}"));
        return;
    }
    let shared_identity = shared.lock().unwrap().identity.clone();
    if peer_id == shared_identity.device_id {
        return;
    }
    if let Some(target) = body.get("targetDeviceId").and_then(Value::as_str) {
        if !target.is_empty() && target != shared_identity.device_id {
            logger.log("入站连接 targetDeviceId 不匹配，已拒绝");
            return;
        }
    }
    let pinned = shared.lock().unwrap().trusted.get(&peer_id).cloned();
    let config = make_client_config(&shared_identity.cert_der, &shared_identity.key_der, pinned);
    let server_name = match rustls::pki_types::ServerName::try_from(peer_id.clone()) {
        Ok(n) => n,
        Err(e) => {
            logger.log(format!("无效的 deviceId 作为 TLS ServerName：{e}"));
            return;
        }
    };
    let conn = match rustls::ClientConnection::new(Arc::new(config), server_name) {
        Ok(c) => c,
        Err(e) => {
            logger.log(format!("创建 TLS 客户端失败：{e}"));
            return;
        }
    };
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
    let mut tls = TlsClientStream::new(conn, tcp);
    if let Err(e) = tls.conn.complete_io(&mut tls.sock) {
        logger.log(format!("入站 TLS 握手失败：{e}"));
        return;
    }
    let peer_cert = tls
        .conn
        .peer_certificates()
        .and_then(|certs| certs.first())
        .map(|c| c.as_ref().to_vec());
    let Some(peer_cert_der) = peer_cert else {
        logger.log("入站 TLS 未取得对端证书");
        return;
    };
    if let Err(e) = verify_peer_cert_id(&peer_cert_der, &peer_id) {
        logger.log(format!("入站 TLS 校验失败：{e}"));
        return;
    }
    let runcommand_enabled = shared.lock().unwrap().opts.runcommand_enabled;
    if let Err(e) = write_line(&mut tls, &identity_full_packet(&shared_identity, runcommand_enabled)) {
        logger.log(format!("入站连接发送加密 identity 失败：{e}"));
        return;
    }
    let encrypted = match read_tls_line(&mut tls, Duration::from_secs(5)) {
        Ok(l) => l,
        Err(e) => {
            logger.log(format!("入站连接读取加密 identity 失败：{e}"));
            return;
        }
    };
    match parse_identity_body(&encrypted) {
        Ok((id, full_body)) => {
            if id != peer_id {
                logger.log("入站加密 identity 的 deviceId 与明文不一致，断开");
                return;
            }
            let mut st = shared.lock().unwrap();
            update_peer_identity(&mut st, &peer_id, &full_body, peer_addr.ip(), 0);
            if let Some(peer) = st.devices.get_mut(&peer_id) {
                peer.cert_der = Some(peer_cert_der.clone());
            }
            drop(st);
        }
        Err(e) => {
            logger.log(format!("入站加密 identity 无效：{e}"));
            return;
        }
    }
    let _ = tls.sock.set_read_timeout(Some(Duration::from_millis(150)));
    run_link(tls, peer_id, peer_addr.ip(), peer_cert_der, shared, logger);
}

fn connect_to_peer(
    peer_id: String,
    address: IpAddr,
    port: u16,
    shared: Arc<Mutex<Shared>>,
    logger: Arc<Logger>,
) {
    let addr = SocketAddr::new(address, port);
    let mut tcp = match TcpStream::connect_timeout(&addr, Duration::from_secs(3)) {
        Ok(s) => s,
        Err(e) => {
            logger.log(format!("连接 {address}:{port} 失败：{e}"));
            return;
        }
    };
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(5)));
    let (shared_identity, runcommand_enabled) = {
        let st = shared.lock().unwrap();
        (st.identity.clone(), st.opts.runcommand_enabled)
    };
    if let Err(e) = write_line(
        &mut tcp,
        &identity_connection_packet(&shared_identity, &peer_id, runcommand_enabled),
    ) {
        logger.log(format!("发送明文 identity 失败：{e}"));
        return;
    }
    let pinned = shared.lock().unwrap().trusted.get(&peer_id).cloned();
    let config = make_server_config(&shared_identity.cert_der, &shared_identity.key_der, pinned);
    let conn = match rustls::ServerConnection::new(Arc::new(config)) {
        Ok(c) => c,
        Err(e) => {
            logger.log(format!("创建 TLS 服务端失败：{e}"));
            return;
        }
    };
    let mut tls = TlsServerStream::new(conn, tcp);
    if let Err(e) = tls.conn.complete_io(&mut tls.sock) {
        logger.log(format!("出站 TLS 握手失败：{e}"));
        return;
    }
    let peer_cert = tls
        .conn
        .peer_certificates()
        .and_then(|certs| certs.first())
        .map(|c| c.as_ref().to_vec());
    let Some(peer_cert_der) = peer_cert else {
        logger.log("出站 TLS 未取得对端证书");
        return;
    };
    if let Err(e) = verify_peer_cert_id(&peer_cert_der, &peer_id) {
        logger.log(format!("出站 TLS 校验失败：{e}"));
        return;
    }
    if let Err(e) = write_line(&mut tls, &identity_full_packet(&shared_identity, runcommand_enabled)) {
        logger.log(format!("出站连接发送加密 identity 失败：{e}"));
        return;
    }
    let encrypted = match read_tls_line(&mut tls, Duration::from_secs(5)) {
        Ok(l) => l,
        Err(e) => {
            logger.log(format!("出站连接读取加密 identity 失败：{e}"));
            return;
        }
    };
    match parse_identity_body(&encrypted) {
        Ok((id, full_body)) => {
            if id != peer_id {
                logger.log("出站加密 identity 的 deviceId 与明文不一致，断开");
                return;
            }
            let mut st = shared.lock().unwrap();
            update_peer_identity(&mut st, &peer_id, &full_body, address, port);
            if let Some(peer) = st.devices.get_mut(&peer_id) {
                peer.cert_der = Some(peer_cert_der.clone());
            }
            drop(st);
        }
        Err(e) => {
            logger.log(format!("出站加密 identity 无效：{e}"));
            return;
        }
    }
    let _ = tls.sock.set_read_timeout(Some(Duration::from_millis(150)));
    run_link(tls, peer_id, address, peer_cert_der, shared, logger);
}

fn spawn_connect_if_needed(
    peer_id: String,
    address: IpAddr,
    port: u16,
    shared: Arc<Mutex<Shared>>,
    logger: Arc<Logger>,
) {
    {
        let mut st = shared.lock().unwrap();
        let now = unix_secs();
        if let Some(peer) = st.devices.get(&peer_id) {
            if peer.connected {
                return;
            }
        }
        if st
            .connecting
            .get(&peer_id)
            .is_some_and(|t| now.saturating_sub(*t) < 5)
        {
            return;
        }
        st.connecting.insert(peer_id.clone(), now);
    }
    let shared_thread = Arc::clone(&shared);
    let logger_thread = Arc::clone(&logger);
    thread::spawn(move || {
        // 每次 UDP 广播都可能触发重连尝试，失败后 5 秒冷却，避免刷屏。
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            connect_to_peer(
                peer_id.clone(),
                address,
                port,
                Arc::clone(&shared_thread),
                Arc::clone(&logger_thread),
            );
        }));
        if result.is_err() {
            logger_thread.log("连接线程发生异常");
        }
    });
}

fn local_ipv4_interfaces() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let mut list = Vec::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if let IfAddr::V4(v4) = iface.addr {
                if v4.ip.is_loopback() {
                    continue;
                }
                let bcast = v4.broadcast.unwrap_or_else(|| {
                    let ip = u32::from(v4.ip);
                    let mask = u32::from(v4.netmask);
                    Ipv4Addr::from(ip | !mask)
                });
                list.push((v4.ip, bcast));
            }
        }
    }
    list
}

fn bind_tcp_listener_with_retry() -> Result<(TcpListener, u16), String> {
    let mut last_err = String::new();
    for attempt in 0..15 {
        for port in MIN_TCP_PORT..=MAX_TCP_PORT {
            match TcpListener::bind(("0.0.0.0", port)) {
                Ok(listener) => {
                    let _ = listener.set_nonblocking(true);
                    return Ok((listener, port));
                }
                Err(e) => last_err = format!("{e}"),
            }
        }
        if attempt < 14 {
            thread::sleep(Duration::from_millis(100));
        }
    }
    Err(format!(
        "无法在 {MIN_TCP_PORT}–{MAX_TCP_PORT} 绑定 TCP 端口：{last_err}"
    ))
}

fn bind_udp_socket_with_retry() -> Result<UdpSocket, String> {
    let mut last_err = String::new();
    for attempt in 0..15 {
        match UdpSocket::bind(("0.0.0.0", UDP_PORT)) {
            Ok(udp) => {
                udp.set_broadcast(true)
                    .map_err(|e| format!("启用 UDP 广播失败：{e}"))?;
                udp.set_read_timeout(Some(Duration::from_millis(500)))
                    .map_err(|e| format!("设置 UDP 超时失败：{e}"))?;
                return Ok(udp);
            }
            Err(e) => {
                last_err = e.to_string();
                if attempt < 14 {
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    Err(format!(
        "绑定 UDP {UDP_PORT} 失败（是否有其它程序或官方 KDE Connect 正在占用 1716？）：{last_err}"
    ))
}

/// 启动节点后台线程（UDP 发现 + TCP 服务），返回共享状态。
/// 供控制台探测程序与 MD3 Notify 内置 KDE 服务共用。
fn start_node(
    opts: ProbeOptions,
    logger: Arc<Logger>,
    events: Option<Sender<KdeEvent>>,
) -> Result<Arc<Mutex<Shared>>, String> {
    fs::create_dir_all(&opts.data_dir).map_err(|e| format!("创建数据目录失败：{e}"))?;
    let identity = load_or_generate_identity(&opts.data_dir, &opts.device_name)?;
    let (tcp_listener, tcp_port) = bind_tcp_listener_with_retry()?;
    let udp = bind_udp_socket_with_retry()?;
    let trusted = load_trusted(&opts.data_dir);
    let running = Arc::new(AtomicBool::new(true));
    let shared = Arc::new(Mutex::new(Shared {
        opts: opts.clone(),
        identity: identity.clone(),
        tcp_port,
        devices: HashMap::new(),
        connections: HashMap::new(),
        conn_seq: 0,
        trusted,
        pending_pair: HashMap::new(),
        pair_requested_at: HashMap::new(),
        connecting: HashMap::new(),
        runcommand_cancels: HashMap::new(),
        runcommand_next_id: 0,
        events,
        running: Arc::clone(&running),
    }));

    logger.log(format!(
        "内置 KDE Connect 已启动：名称=\"{}\" deviceId={}",
        identity.device_name, identity.device_id
    ));
    logger.log(format!(
        "监听 UDP {UDP_PORT}、TCP {tcp_port}；数据目录：{}",
        opts.data_dir.display()
    ));
    let local_ifs = local_ipv4_interfaces();
    if local_ifs.is_empty() {
        logger.log("未检测到可用的非回环 IPv4 网卡；请确认已连接 Wi-Fi/有线网络");
    } else {
        for (ip, bcast) in &local_ifs {
            logger.log(format!("本机 IPv4：{ip}（子网广播 {bcast}）"));
        }
    }
    if opts.auto_accept {
        logger.log("自动接受手机发起的配对请求：已开启");
    } else {
        logger.log("自动接受手机发起的配对请求：未开启（由手机端接受电脑发起的配对请求）");
    }
    logger.log(format!(
        "RunCommand 远程命令插件：{}（{} 条命令）",
        if opts.runcommand_enabled {
            "已开启"
        } else {
            "未开启"
        },
        opts.runcommand_commands.len()
    ));

    // TCP 服务线程（非阻塞 accept + 运行标志，禁用内置服务时可及时释放 1716 端口）
    {
        let shared = Arc::clone(&shared);
        let logger = Arc::clone(&logger);
        let running = Arc::clone(&running);
        thread::spawn(move || {
            loop {
                if !running.load(Ordering::Relaxed) {
                    break;
                }
                match tcp_listener.accept() {
                    Ok((stream, addr)) => {
                        let _ = stream.set_nonblocking(false);
                        logger.log(format!("收到 TCP 连接：{addr}"));
                        let shared = Arc::clone(&shared);
                        let logger = Arc::clone(&logger);
                        thread::spawn(move || {
                            if node_running(&shared) {
                                handle_incoming_connection(stream, addr, shared, logger);
                            }
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(80));
                    }
                    Err(e) => {
                        logger.log(format!("TCP accept 失败：{e}"));
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        });
    }

    // UDP 发现线程
    {
        let shared = Arc::clone(&shared);
        let logger = Arc::clone(&logger);
        let udp_thread = Arc::new(udp);
        let identity = identity.clone();
        thread::spawn(move || {
            let mut last_broadcast = Instant::now() - Duration::from_secs(10);
            let mut last_udp_error_log: Option<Instant> = None;
            let mut buf = [0u8; 8192];
            loop {
                if !node_running(&shared) {
                    break;
                }
                let any_connected = shared.lock().unwrap().devices.values().any(|p| p.connected);
                // 已连接时停止周期性 UDP 广播：Android 收到广播会主动重连并替换旧 socket，
                // 3 秒一广播会导致每 3 秒重连一次。未连接时每 8 秒广播一次即可。
                if !any_connected && last_broadcast.elapsed() >= Duration::from_secs(8) {
                    last_broadcast = Instant::now();
                    let packet = identity_udp_packet(&identity, tcp_port);
                    if let Ok(mut bytes) = serde_json::to_vec(&packet) {
                        bytes.push(b'\n');
                        let mut last_err: Option<String> = None;
                        if let Err(e) = udp_thread.send_to(&bytes, ("255.255.255.255", UDP_PORT)) {
                            last_err = Some(format!("255.255.255.255: {e}"));
                        }
                        for (ip, bcast) in local_ipv4_interfaces() {
                            if ip.is_link_local() {
                                continue;
                            }
                            if let Err(e) = udp_thread.send_to(&bytes, (bcast, UDP_PORT)) {
                                last_err = Some(format!("{bcast}: {e}"));
                            }
                        }
                        if let Some(err) = last_err {
                            let should_log = last_udp_error_log
                                .map(|t| t.elapsed() >= Duration::from_secs(10))
                                .unwrap_or(true);
                            if should_log {
                                last_udp_error_log = Some(Instant::now());
                                logger
                                    .log(format!("UDP 广播发送失败：{err}（检查防火墙/代理 TUN）"));
                            }
                        }
                    }
                }
                match udp_thread.recv_from(&mut buf) {
                    Ok((n, sender)) => {
                        if sender.ip().is_loopback() {
                            continue;
                        }
                        let Ok((peer_id, body)) = parse_identity_body(&buf[..n]) else {
                            continue;
                        };
                        let own_id = shared.lock().unwrap().identity.device_id.clone();
                        if peer_id == own_id {
                            continue;
                        }
                        if validate_protocol(&body).is_err() {
                            continue;
                        }
                        let peer_port = json_u64(body.get("tcpPort")).unwrap_or(0);
                        if !(MIN_TCP_PORT as u64..=MAX_TCP_PORT as u64).contains(&peer_port) {
                            continue;
                        }
                        let mut st = shared.lock().unwrap();
                        let previously_seen = st
                            .devices
                            .get(&peer_id)
                            .map(|p| unix_secs().saturating_sub(p.last_seen) <= 20)
                            .unwrap_or(false);
                        update_peer_identity(
                            &mut st,
                            &peer_id,
                            &body,
                            sender.ip(),
                            peer_port as u16,
                        );
                        let name = st
                            .devices
                            .get(&peer_id)
                            .and_then(|p| p.device_name.clone())
                            .unwrap_or_else(|| peer_id.clone());
                        drop(st);
                        if !previously_seen {
                            logger.log(format!(
                                "发现设备：{name}（{peer_id}，{}:{}）",
                                sender.ip(),
                                peer_port
                            ));
                        }
                        // 回一个单播 UDP identity，帮助尚未发现本机的设备尽快响应
                        let reply = identity_udp_packet(&identity, tcp_port);
                        if let Ok(mut bytes) = serde_json::to_vec(&reply) {
                            bytes.push(b'\n');
                            let _ = udp_thread.send_to(&bytes, (sender.ip(), UDP_PORT));
                        }
                        spawn_connect_if_needed(
                            peer_id,
                            sender.ip(),
                            peer_port as u16,
                            Arc::clone(&shared),
                            Arc::clone(&logger),
                        );
                    }
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::WouldBlock
                                | io::ErrorKind::TimedOut
                                | io::ErrorKind::Interrupted
                        ) => {}
                    Err(e) => {
                        logger.log(format!("UDP 接收失败：{e}"));
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        });
    }

    Ok(shared)
}

/// 可嵌入 MD3 Notify 的内置 KDE Connect 服务句柄。
pub struct KdeService {
    shared: Arc<Mutex<Shared>>,
    logger: Arc<Logger>,
    events_rx: Receiver<KdeEvent>,
}

impl KdeService {
    pub fn start(opts: ProbeOptions) -> Result<Self, String> {
        let mut opts = opts;
        opts.device_name = sanitize_device_name(&opts.device_name);
        fs::create_dir_all(&opts.data_dir).map_err(|e| format!("创建数据目录失败：{e}"))?;
        let logger = Arc::new(
            Logger::new(&opts.data_dir.join("kde.log"), false)
                .map_err(|e| format!("打开 KDE 日志失败：{e}"))?,
        );
        let (tx, rx) = mpsc::channel::<KdeEvent>();
        let shared = start_node(opts, Arc::clone(&logger), Some(tx))?;
        Ok(Self {
            shared,
            logger,
            events_rx: rx,
        })
    }

    pub fn try_recv_event(&self) -> Option<KdeEvent> {
        self.events_rx.try_recv().ok()
    }

    pub fn has_connection(&self) -> bool {
        let st = self.shared.lock().unwrap();
        st.devices
            .iter()
            .any(|(id, p)| p.connected && st.connections.contains_key(id))
    }

    pub fn status_text(&self) -> String {
        let st = self.shared.lock().unwrap();
        if let Some(p) = st.devices.values().find(|p| p.connected) {
            let name = p.device_name.as_deref().unwrap_or("手机");
            return format!(
                "运行中 · 已连接：{name}{}",
                if st.trusted.contains_key(
                    st.devices
                        .iter()
                        .find(|(_, d)| d.connected)
                        .map(|(id, _)| id)
                        .map(String::as_str)
                        .unwrap_or("")
                ) {
                    "（已配对）"
                } else {
                    "（等待手机接受配对）"
                }
            );
        }
        if !st.trusted.is_empty() {
            if st.devices.is_empty() {
                "运行中 · 已配对设备离线，请打开手机 KDE Connect".to_string()
            } else {
                "运行中 · 已发现设备，正在连接/等待手机接受配对…".to_string()
            }
        } else if st.devices.is_empty() {
            "运行中 · 等待手机连接（请确认同一 Wi-Fi 且手机 KDE Connect 已打开）".to_string()
        } else {
            "运行中 · 已发现设备，等待连接/配对…".to_string()
        }
    }

    pub fn send_clipboard(&self, text: &str) -> Result<usize, String> {
        broadcast_packet(
            &self.shared,
            &json!({
                "id": 0,
                "type": "kdeconnect.clipboard",
                "body": { "content": text }
            }),
        )
    }

    /// 触发手机通知上的某个操作按钮（`actions` 里的原始标题）。
    pub fn send_notification_action(
        &self,
        device_id: &str,
        notification_key: &str,
        action: &str,
    ) -> Result<(), String> {
        if device_id.trim().is_empty() {
            return Err("缺少来源设备 ID".to_string());
        }
        self.send_to_peer(
            device_id.trim(),
            &json!({
                "id": 0,
                "type": "kdeconnect.notification.action",
                "body": { "key": notification_key, "action": action }
            }),
        )?;
        self.logger.log(format!(
            "已向 {device_id} 发送通知动作：{action}（key={notification_key}）"
        ));
        Ok(())
    }

    /// 直接回复手机可回复通知（聊天类），使用通知里的 `requestReplyId`。
    pub fn send_notification_reply(
        &self,
        device_id: &str,
        request_reply_id: &str,
        message: &str,
    ) -> Result<(), String> {
        if device_id.trim().is_empty() {
            return Err("缺少来源设备 ID".to_string());
        }
        self.send_to_peer(
            device_id.trim(),
            &json!({
                "id": 0,
                "type": "kdeconnect.notification.reply",
                "body": { "requestReplyId": request_reply_id, "message": message }
            }),
        )?;
        self.logger.log(format!(
            "已向 {device_id} 发送通知回复（replyId={request_reply_id}，{} 字）",
            message.chars().count()
        ));
        Ok(())
    }

    pub fn ping(&self, text: &str) -> Result<usize, String> {
        broadcast_packet(
            &self.shared,
            &json!({
                "id": 0,
                "type": "kdeconnect.ping",
                "body": { "message": text }
            }),
        )
    }

    pub fn send_file(&self, path: &Path) -> Result<(), String> {
        start_send_file(path, &self.shared, &self.logger, None)
    }

    pub fn send_file_to(&self, target_id: Option<&str>, path: &Path) -> Result<(), String> {
        start_send_file(path, &self.shared, &self.logger, target_id)
    }

    /// 已配对设备：返回 (id, 名称, 是否已连接)。
    pub fn paired_devices(&self) -> Vec<(String, String, bool)> {
        let st = self.shared.lock().unwrap();
        let mut list: Vec<(String, String, bool)> = st
            .trusted
            .keys()
            .map(|id| {
                let peer = st.devices.get(id);
                let name = peer
                    .and_then(|p| p.device_name.clone())
                    .unwrap_or_else(|| id.clone());
                let connected = peer
                    .map(|p| p.connected && st.connections.contains_key(id))
                    .unwrap_or(false);
                (id.clone(), name, connected)
            })
            .collect();
        list.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        list
    }

    /// 待确认的手机发起配对请求：返回 (id, 名称)。
    pub fn pending_pairings(&self) -> Vec<(String, String)> {
        let st = self.shared.lock().unwrap();
        st.pending_pair
            .keys()
            .map(|id| {
                let name = st
                    .devices
                    .get(id)
                    .and_then(|p| p.device_name.clone())
                    .unwrap_or_else(|| id.clone());
                (id.clone(), name)
            })
            .collect()
    }

    fn send_to_peer(&self, device_id: &str, packet: &Value) -> Result<(), String> {
        let line = packet.to_string();
        let st = self.shared.lock().unwrap();
        let Some((_, tx)) = st.connections.get(device_id) else {
            return Err("设备连接已失效".to_string());
        };
        tx.send(line).map_err(|e| format!("发送数据包失败：{e}"))
    }

    pub fn accept_pairing(&self, device_id: &str) -> Result<(), String> {
        let cert = {
            let mut st = self.shared.lock().unwrap();
            let Some(cert) = st.devices.get(device_id).and_then(|p| p.cert_der.clone()) else {
                return Err("缺少对方设备证书，请等待手机重新发起配对".to_string());
            };
            save_trusted(&mut st, &self.logger, device_id, &cert);
            st.pair_requested_at.remove(device_id);
            cert
        };
        let _ = cert;
        self.logger.log(format!("已接受配对请求：{device_id}"));
        let _ = self.send_to_peer(
            device_id,
            &json!({
                "id": 0,
                "type": "kdeconnect.pair",
                "body": { "pair": true }
            }),
        );
        let name = {
            let st = self.shared.lock().unwrap();
            st.devices
                .get(device_id)
                .and_then(|p| p.device_name.clone())
                .unwrap_or_else(|| device_id.to_string())
        };
        emit_event(
            &self.shared,
            KdeEvent::Status(format!("已接受配对：{name}")),
        );
        Ok(())
    }

    pub fn reject_pairing(&self, device_id: &str) -> Result<(), String> {
        {
            let mut st = self.shared.lock().unwrap();
            st.pending_pair.remove(device_id);
            st.pair_requested_at.remove(device_id);
        }
        self.logger.log(format!("已拒绝配对请求：{device_id}"));
        let _ = self.send_to_peer(
            device_id,
            &json!({
                "id": 0,
                "type": "kdeconnect.pair",
                "body": { "pair": false }
            }),
        );
        Ok(())
    }

    pub fn forget_device(&self, device_id: &str) -> Result<(), String> {
        let name = {
            let mut st = self.shared.lock().unwrap();
            let name = st
                .devices
                .get(device_id)
                .and_then(|p| p.device_name.clone())
                .unwrap_or_else(|| device_id.to_string());
            remove_trusted(&mut st, &self.logger, device_id);
            name
        };
        let _ = self.send_to_peer(
            device_id,
            &json!({
                "id": 0,
                "type": "kdeconnect.pair",
                "body": { "pair": false }
            }),
        );
        emit_event(
            &self.shared,
            KdeEvent::Status(format!("已取消配对：{name}")),
        );
        Ok(())
    }

    pub fn receive_dir(&self, fallback: &Path) -> PathBuf {
        let st = self.shared.lock().unwrap();
        st.opts
            .receive_dir
            .clone()
            .unwrap_or_else(|| fallback.join("received"))
    }

    pub fn probe_ip(&self, ip: IpAddr, port: u16) -> Result<(), String> {
        let sock =
            UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| format!("创建 UDP 套接字失败：{e}"))?;
        let packet = {
            let st = self.shared.lock().unwrap();
            identity_udp_packet(&st.identity, st.tcp_port)
        };
        let mut bytes = serde_json::to_vec(&packet).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        sock.send_to(&bytes, (ip, port))
            .map_err(|e| format!("向 {ip}:{port} 发送 UDP identity 失败：{e}"))?;
        Ok(())
    }
}

impl Drop for KdeService {
    fn drop(&mut self) {
        let running = self.shared.lock().unwrap().running.clone();
        running.store(false, Ordering::Relaxed);
    }
}

fn broadcast_packet(shared: &Arc<Mutex<Shared>>, packet: &Value) -> Result<usize, String> {
    let st = shared.lock().unwrap();
    let targets: Vec<Sender<String>> = st.connections.values().map(|(_, tx)| tx.clone()).collect();
    if targets.is_empty() {
        return Err("没有已连接的手机（请确认手机 KDE Connect 已打开且已配对）".to_string());
    }
    let line = packet.to_string();
    for tx in &targets {
        let _ = tx.send(line.clone());
    }
    Ok(targets.len())
}

pub fn run_probe(mut opts: ProbeOptions) -> Result<(), String> {
    opts.device_name = sanitize_device_name(&opts.device_name);
    fs::create_dir_all(&opts.data_dir).map_err(|e| format!("创建数据目录失败：{e}"))?;
    let logger = Arc::new(
        Logger::new(&opts.data_dir.join("kde-probe.log"), true)
            .map_err(|e| format!("打开日志失败：{e}"))?,
    );
    let shared = start_node(opts.clone(), Arc::clone(&logger), None)?;
    logger.log("命令：list / diag / probe-ip <手机IP> / pair <id前缀> / accept [id前缀] / reject [id前缀] / ping <文本> / clip <文本> / send <文件路径> / quit");

    // 控制台命令循环
    let stdin = io::stdin();
    loop {
        let mut line = String::new();
        match stdin.read_line(&mut line) {
            Ok(0) => {
                logger.log("标准输入已关闭；探测程序继续运行，按 Ctrl+C 退出");
                loop {
                    thread::sleep(Duration::from_secs(3600));
                }
            }
            Ok(_) => {
                let cmd = line.trim();
                if cmd.is_empty() {
                    continue;
                }
                if let Err(e) = handle_command(cmd, &shared, &logger) {
                    logger.log(format!("命令失败：{e}"));
                }
                if cmd == "quit" || cmd == "exit" {
                    break;
                }
            }
            Err(e) => {
                logger.log(format!("读取标准输入失败：{e}"));
                thread::sleep(Duration::from_millis(500));
            }
        }
    }
    Ok(())
}

/// 本地自检：生成两张自签证书，完成一次双向 TLS（含证书 pin 校验）握手并交换一行数据。
/// CI 在 Windows runner 上运行它，确认 rustls/ring 与证书编解码在目标平台可用。
pub fn self_test() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("md3-kde-selftest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| format!("创建自检目录失败：{e}"))?;
    let a = load_or_generate_identity(&dir.join("a"), "SelfTestA")?;
    let b = load_or_generate_identity(&dir.join("b"), "SelfTestB")?;
    let listener =
        TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("自检绑定端口失败：{e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("自检读取端口失败：{e}"))?;
    let a_server = a.clone();
    let b_cert = b.cert_der.clone();
    let server_thread = thread::spawn(move || -> Result<(), String> {
        let (tcp, _) = listener
            .accept()
            .map_err(|e| format!("自检 accept 失败：{e}"))?;
        tcp.set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|e| e.to_string())?;
        let cfg = make_server_config(&a_server.cert_der, &a_server.key_der, Some(b_cert));
        let conn = rustls::ServerConnection::new(Arc::new(cfg)).map_err(|e| e.to_string())?;
        let mut tls = TlsServerStream::new(conn, tcp);
        tls.conn
            .complete_io(&mut tls.sock)
            .map_err(|e| format!("自检服务端 TLS 握手失败：{e}"))?;
        let cert = tls
            .conn
            .peer_certificates()
            .and_then(|certs| certs.first())
            .map(|c| c.as_ref().to_vec())
            .ok_or_else(|| "自检服务端未收到客户端证书".to_string())?;
        let cn = certificate_common_name(&cert)
            .ok_or_else(|| "自检服务端解析客户端 CN 失败".to_string())?;
        if cn != b.device_id {
            return Err(format!(
                "自检服务端客户端 CN 不匹配：{cn} != {}",
                b.device_id
            ));
        }
        write_line(&mut tls, &json!({"hello": "from-server"})).map_err(|e| e.to_string())?;
        let line = read_tls_line(&mut tls, Duration::from_secs(5))?;
        let value: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
        if value.get("hello").and_then(Value::as_str) != Some("from-client") {
            return Err("自检服务端收到内容不匹配".to_string());
        }
        Ok(())
    });
    let tcp = TcpStream::connect(addr).map_err(|e| format!("自检连接失败：{e}"))?;
    tcp.set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;
    let cfg = make_client_config(&b.cert_der, &b.key_der, Some(a.cert_der.clone()));
    let server_name =
        rustls::pki_types::ServerName::try_from(a.device_id.clone()).map_err(|e| e.to_string())?;
    let conn =
        rustls::ClientConnection::new(Arc::new(cfg), server_name).map_err(|e| e.to_string())?;
    let mut tls = TlsClientStream::new(conn, tcp);
    tls.conn
        .complete_io(&mut tls.sock)
        .map_err(|e| format!("自检客户端 TLS 握手失败：{e}"))?;
    let cert = tls
        .conn
        .peer_certificates()
        .and_then(|certs| certs.first())
        .map(|c| c.as_ref().to_vec())
        .ok_or_else(|| "自检客户端未收到服务端证书".to_string())?;
    let cn =
        certificate_common_name(&cert).ok_or_else(|| "自检客户端解析服务端 CN 失败".to_string())?;
    if cn != a.device_id {
        return Err(format!(
            "自检客户端服务端 CN 不匹配：{cn} != {}",
            a.device_id
        ));
    }
    write_line(&mut tls, &json!({"hello": "from-client"})).map_err(|e| e.to_string())?;
    let line = read_tls_line(&mut tls, Duration::from_secs(5))?;
    let value: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
    if value.get("hello").and_then(Value::as_str) != Some("from-server") {
        return Err("自检客户端收到内容不匹配".to_string());
    }
    let server_result = server_thread
        .join()
        .map_err(|_| "自检服务端线程异常".to_string())?;
    let _ = fs::remove_dir_all(&dir);
    server_result?;
    Ok(())
}

fn handle_command(
    cmd_line: &str,
    shared: &Arc<Mutex<Shared>>,
    logger: &Arc<Logger>,
) -> Result<(), String> {
    let mut parts = cmd_line.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("").trim();
    match cmd {
        "quit" | "exit" => Ok(()),
        "help" => {
            logger.log("命令：list / diag / probe-ip <手机IP> / pair <id前缀> / accept [id前缀] / reject [id前缀] / ping <文本> / clip <文本> / send <文件路径> / quit");
            Ok(())
        }
        "diag" => {
            let st = shared.lock().unwrap();
            logger.log(format!(
                "诊断：deviceId={} TCP={} UDP={} 设备数={} 连接数={} 已信任设备数={}",
                st.identity.device_id,
                st.tcp_port,
                UDP_PORT,
                st.devices.len(),
                st.connections.len(),
                st.trusted.len()
            ));
            drop(st);
            for (ip, bcast) in local_ipv4_interfaces() {
                logger.log(format!("本机 IPv4：{ip}（子网广播 {bcast}）"));
            }
            Ok(())
        }
        "probe-ip" | "probe" => {
            let mut args = arg.split_whitespace();
            let ip_str = args.next().ok_or_else(|| "用法：probe-ip <手机IP> [端口，默认 1716]".to_string())?;
            let ip: IpAddr = ip_str.parse().map_err(|_| format!("无效的 IP 地址：{ip_str}"))?;
            let port: u16 = args.next().map(|p| p.parse()).transpose().map_err(|_| "无效的端口".to_string())?.unwrap_or(UDP_PORT);
            let packet = {
                let st = shared.lock().unwrap();
                identity_udp_packet(&st.identity, st.tcp_port)
            };
            let mut bytes = serde_json::to_vec(&packet).map_err(|e| e.to_string())?;
            bytes.push(b'\n');
            let sock = UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| format!("创建 UDP 套接字失败：{e}"))?;
            sock.send_to(&bytes, (ip, port)).map_err(|e| format!("向 {ip}:{port} 发送 UDP identity 失败：{e}"))?;
            logger.log(format!("已向 {ip}:{port} 单播 UDP identity；若手机收到，会主动连接本机 TCP 端口"));
            Ok(())
        }
        "list" => {
            let st = shared.lock().unwrap();
            if st.devices.is_empty() {
                logger.log("尚未发现设备。请确认手机和电脑在同一 Wi-Fi，且手机 KDE Connect 已打开。");
                return Ok(());
            }
            for (id, p) in &st.devices {
                logger.log(format!(
                    "- {}{} name=\"{}\" type={} addr={}:{} paired={} connected={} pending={}",
                    id.chars().take(8).collect::<String>(),
                    if id.len() > 8 { "…" } else { "" },
                    p.device_name.as_deref().unwrap_or("?"),
                    p.device_type.as_deref().unwrap_or("?"),
                    p.address,
                    p.tcp_port,
                    p.paired,
                    p.connected,
                    st.pending_pair.contains_key(id)
                ));
            }
            Ok(())
        }
        "pair" => {
            if arg.is_empty() {
                return Err("用法：pair <id前缀>".to_string());
            }
            let st = shared.lock().unwrap();
            let target = st
                .devices
                .keys()
                .find(|id| id.starts_with(arg))
                .cloned()
                .ok_or_else(|| format!("找不到以 {arg} 开头的设备"))?;
            let Some((_, tx)) = st.connections.get(&target) else {
                return Err("设备尚未连接；等待发现/自动连接后再试".to_string());
            };
            let packet = json!({
                "id": 0,
                "type": "kdeconnect.pair",
                "body": { "pair": true, "timestamp": unix_secs() }
            });
            tx.send(packet.to_string()).map_err(|_| "连接已断开".to_string())?;
            drop(st);
            shared.lock().unwrap().pair_requested_at.insert(target.clone(), unix_secs());
            logger.log(format!("已向 {target} 发送配对请求，请在手机上确认"));
            Ok(())
        }
        "accept" | "reject" => {
            let mut st = shared.lock().unwrap();
            let target = if arg.is_empty() {
                st.pending_pair
                    .keys()
                    .next()
                    .cloned()
                    .ok_or_else(|| "没有待处理的配对请求".to_string())?
            } else {
                st.pending_pair
                    .keys()
                    .find(|id| id.starts_with(arg))
                    .cloned()
                    .ok_or_else(|| format!("找不到以 {arg} 开头的待处理配对请求"))?
            };
            let Some((_, tx)) = st.connections.get(&target).cloned() else {
                return Err("该设备的连接已断开".to_string());
            };
            if cmd == "accept" {
                let cert = st
                    .devices
                    .get(&target)
                    .and_then(|p| p.cert_der.clone())
                    .ok_or_else(|| "缺少对端证书，无法保存信任".to_string())?;
                let packet = json!({
                    "id": 0,
                    "type": "kdeconnect.pair",
                    "body": { "pair": true }
                });
                tx.send(packet.to_string()).map_err(|_| "连接已断开".to_string())?;
                st.pending_pair.remove(&target);
                save_trusted(&mut st, logger, &target, &cert);
                logger.log(format!("已接受并保存配对：{target}"));
            } else {
                let packet = json!({
                    "id": 0,
                    "type": "kdeconnect.pair",
                    "body": { "pair": false }
                });
                tx.send(packet.to_string()).map_err(|_| "连接已断开".to_string())?;
                st.pending_pair.remove(&target);
                logger.log(format!("已拒绝配对：{target}"));
            }
            Ok(())
        }
        "ping" => {
            let st = shared.lock().unwrap();
            let targets: Vec<(String, Sender<String>)> = st
                .connections
                .iter()
                .map(|(id, (_, tx))| (id.clone(), tx.clone()))
                .collect();
            if targets.is_empty() {
                return Err("没有已连接的设备".to_string());
            }
            let packet = json!({
                "id": 0,
                "type": "kdeconnect.ping",
                "body": { "message": arg }
            });
            for (id, tx) in &targets {
                let _ = tx.send(packet.to_string());
                logger.log(format!("已向 {id} 发送 PING：{}", log_value_preview(arg, 80)));
            }
            Ok(())
        }
        "clip" | "clipboard" => {
            if arg.is_empty() {
                return Err("用法：clip <要发送的文本>".to_string());
            }
            let st = shared.lock().unwrap();
            let targets: Vec<(String, Sender<String>)> = st
                .connections
                .iter()
                .map(|(id, (_, tx))| (id.clone(), tx.clone()))
                .collect();
            if targets.is_empty() {
                return Err("没有已连接的设备".to_string());
            }
            let packet = json!({
                "id": 0,
                "type": "kdeconnect.clipboard",
                "body": { "content": arg }
            });
            for (id, tx) in &targets {
                let _ = tx.send(packet.to_string());
                logger.log(format!("已向 {id} 发送剪贴板：{}", log_value_preview(arg, 80)));
            }
            Ok(())
        }
        "send" => {
            if arg.is_empty() {
                return Err("用法：send <文件路径>".to_string());
            }
            start_send_file(Path::new(arg), shared, logger, None)
        }
        _ if cmd.starts_with('.') || cmd.ends_with(".exe") => Err(
            "这里已经是 kde-probe 的命令行；不要再输入 .\\kde-probe.exe。要重启请先输入 quit，再在外层 PowerShell 运行"
                .to_string(),
        ),
        _ => Err(format!("未知命令：{cmd}（输入 help 查看命令）")),
    }
}
