//! Syncthing 本地 REST API 客户端（供设置窗口「Syncthing」页后台线程调用）：
//! - 自动从 Syncthing 配置目录 `config.xml` 读取 `<apikey>` 与 `<gui><address>`；
//! - 纯 `std::net::TcpStream` HTTP/1.1 实现（不引入额外 HTTP 依赖），支持 Content-Length 与 chunked；
//! - 所有函数均为同步阻塞函数，调用方必须放到后台线程，禁止在 UI 线程执行；
//! - 不在日志或错误信息中输出 API Key。

use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const DEFAULT_WEB_URL: &str = "http://127.0.0.1:8384";

#[derive(Debug, Clone)]
pub struct SyncthingEndpointInput {
    pub base_dir: PathBuf,
    pub home_dir: String,
    pub web_url: String,
    pub api_key_override: String,
}

impl Default for SyncthingEndpointInput {
    fn default() -> Self {
        Self {
            base_dir: PathBuf::new(),
            home_dir: String::new(),
            web_url: DEFAULT_WEB_URL.to_string(),
            api_key_override: String::new(),
        }
    }
}

#[derive(Clone)]
pub struct SyncthingEndpoint {
    pub base_url: String,
    pub api_key: String,
    pub config_xml: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ServiceConnState {
    #[default]
    Unknown,
    Running,
    NotRunning,
    ConnectionFailed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncthingFolderInfo {
    pub id: String,
    pub label: String,
    pub path: String,
    pub type_label: String,
    pub type_code: i32,
    pub state_label: String,
    pub state_tone: i32,
    pub paused: bool,
    pub devices_label: String,
    pub device_ids: Vec<String>,
    pub preset_ok: bool,
    /// 文件夹配置里的 `ignoreDelete`：开启后忽略其他端的删除操作
    pub ignore_delete: bool,
    /// `/rest/db/status` 的 `error` 简短原因（仅异常态非空）
    pub error_detail: String,
    /// 错误原因包含 folder marker missing，或本地 `.stfolder` 缺失：可一键恢复标记
    pub can_recover_marker: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncthingDeviceInfo {
    pub device_id: String,
    pub name: String,
    pub status_label: String,
    pub online: bool,
    pub is_self: bool,
    pub status_tone: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncthingPendingDevice {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub time: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncthingPendingFolder {
    pub device_id: String,
    pub folder_id: String,
    pub label: String,
    pub offered_by: String,
    pub offered_name: String,
    pub default_path: String,
}

impl SyncthingPendingFolder {
    pub fn key(&self) -> String {
        format!("{}|{}", self.device_id, self.folder_id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncthingSnapshot {
    pub conn_state: ServiceConnState,
    pub status_text: String,
    pub message: String,
    pub version: String,
    pub device_id: String,
    pub web_url: String,
    pub config_xml: String,
    pub folders: Vec<SyncthingFolderInfo>,
    pub devices: Vec<SyncthingDeviceInfo>,
    pub pending_devices: Vec<SyncthingPendingDevice>,
    pub pending_folders: Vec<SyncthingPendingFolder>,
}

#[derive(Debug, Clone)]
pub struct SyncthingFolderDraft {
    pub editing: bool,
    pub original_id: String,
    pub id: String,
    pub label: String,
    pub path: String,
    pub folder_type: String,
    pub device_ids: Vec<String>,
    pub fast_preset: bool,
    pub ignore_delete: bool,
}

#[derive(Debug, Clone)]
pub enum SyncthingCommand {
    ScanFolder(String),
    SetFolderPaused {
        id: String,
        paused: bool,
    },
    RemoveFolder(String),
    SaveFolder(SyncthingFolderDraft),
    ApplyFastPreset(String),
    AddDevice {
        device_id: String,
        name: String,
    },
    RemoveDevice(String),
    AcceptPendingDevice {
        device_id: String,
        name: String,
        address: String,
    },
    IgnorePendingDevice(String),
    AcceptPendingFolder {
        device_id: String,
        folder_id: String,
        label: String,
        path: String,
    },
    IgnorePendingFolder {
        device_id: String,
        folder_id: String,
    },
    RecoverFolderMarker {
        id: String,
    },
}

#[derive(Debug, Clone)]
pub enum ApiError {
    Connect(String),
    Unauthorized(u16),
    Http(u16, String),
    Invalid(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Connect(e) => write!(f, "无法连接 Syncthing Web 接口：{e}"),
            ApiError::Unauthorized(code) => write!(
                f,
                "Syncthing 拒绝访问（HTTP {code}）：API Key 无效或缺失，请在 Syncthing 数据目录 config.xml 或本页「API Key」中填写"
            ),
            ApiError::Http(code, body) => {
                let brief = body.trim().lines().next().unwrap_or("").trim();
                if brief.is_empty() {
                    write!(f, "Syncthing 返回 HTTP {code}")
                } else {
                    write!(f, "Syncthing 返回 HTTP {code}：{}", truncate(brief, 160))
                }
            }
            ApiError::Invalid(msg) => write!(f, "{msg}"),
        }
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    let mut out: String = text.chars().take(max_chars).collect();
    if text.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// 从配置目录查找 `config.xml`：优先用户配置的 `--home` 目录，其次默认 `%LOCALAPPDATA%\Syncthing` 等。
pub fn locate_config_xml(input: &SyncthingEndpointInput) -> Option<PathBuf> {
    let home = input.home_dir.trim();
    if !home.is_empty() {
        // 用户显式指定了 --home：只在该目录中定位 config.xml，找不到时不回退到其他目录，避免读错配置
        let p = PathBuf::from(home);
        if p.is_file() {
            return Some(p);
        }
        let cfg = p.join("config.xml");
        return if cfg.is_file() { Some(cfg) } else { None };
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(&local_appdata)
                .join("Syncthing")
                .join("config.xml"),
        );
    }
    candidates.push(input.base_dir.join("config.xml"));
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let root = PathBuf::from(appdata);
        candidates.push(root.join("Syncthing").join("config.xml"));
        candidates.push(root.join("SyncTrayzor").join("config").join("config.xml"));
        candidates.push(
            root.join("SyncTrayzor")
                .join("syncthing-config")
                .join("config.xml"),
        );
        candidates.push(root.join("SyncTrayzor").join("config.xml"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let value = xml[start..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn extract_gui_block(xml: &str) -> &str {
    let Some(pos) = xml.find("<gui") else {
        return xml;
    };
    let tail = &xml[pos..];
    let Some(open_end) = tail.find('>') else {
        return xml;
    };
    let after = &tail[open_end + 1..];
    let end = after.find("</gui>").unwrap_or(after.len());
    &after[..end]
}

fn extract_config_xml_fields(xml: &str) -> (Option<String>, Option<String>) {
    let api_key = extract_tag(xml, "apikey");
    let gui = extract_gui_block(xml);
    let address = extract_tag(gui, "address");
    (api_key, address)
}

fn normalize_http_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_WEB_URL.to_string()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    }
}

fn address_to_url(address: &str) -> Option<String> {
    let a = address.trim();
    if a.is_empty() {
        return None;
    }
    if a.starts_with("http://") || a.starts_with("https://") {
        return Some(normalize_http_url(a));
    }
    let host_port = a.split('/').next().unwrap_or(a).trim();
    if host_port.is_empty() {
        return None;
    }
    let (host, port) = if let Some(rest) = host_port.strip_prefix('[') {
        // IPv6：[::]:8384 / [::1]:8384
        if let Some(end) = rest.find(']') {
            let host = &rest[..end];
            let port = rest[end + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(8384);
            (host.to_string(), port)
        } else {
            (host_port.to_string(), 8384)
        }
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            (h.to_string(), port)
        } else {
            (host_port.to_string(), 8384)
        }
    } else {
        (host_port.to_string(), 8384)
    };
    let host = if host.is_empty() || host == "0.0.0.0" || host == "::" {
        "127.0.0.1".to_string()
    } else {
        host
    };
    let host_part = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    Some(format!("http://{host_part}:{port}"))
}

/// 解析 REST 端点：手动填写的 Web 地址优先；若 Web 地址为空或仍为默认值且 config.xml 写了监听地址，
/// 自动采用 config.xml 的监听地址；API Key 手动覆盖优先于 config.xml 中的 `<apikey>`。
pub fn resolve_endpoint(input: &SyncthingEndpointInput) -> SyncthingEndpoint {
    let config_xml = locate_config_xml(input);
    let (api_key_cfg, address_cfg) = config_xml
        .as_ref()
        .and_then(|p| fs::read_to_string(p).ok())
        .map(|xml| extract_config_xml_fields(&xml))
        .unwrap_or((None, None));
    let config_address_url = address_cfg.as_deref().and_then(address_to_url);
    let manual = normalize_http_url(&input.web_url);
    let manual_is_default = manual == DEFAULT_WEB_URL;
    let base_url = if manual_is_default {
        config_address_url.clone().unwrap_or(manual)
    } else {
        manual
    };
    let override_key = input.api_key_override.trim().to_string();
    let api_key = if !override_key.is_empty() {
        override_key
    } else {
        api_key_cfg.unwrap_or_default()
    };
    SyncthingEndpoint {
        base_url,
        api_key,
        config_xml,
    }
}

struct ParsedUrl {
    host: String,
    port: u16,
    base_path: String,
}

fn parse_http_url(url: &str) -> Result<ParsedUrl, ApiError> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        ApiError::Invalid(
            "Syncthing Web 地址目前仅支持 http://（例如 http://127.0.0.1:8384）".to_string(),
        )
    })?;
    let (host_port, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/').to_string()),
        None => (rest, String::new()),
    };
    let host_port = host_port.rsplit('@').next().unwrap_or(host_port).trim();
    if host_port.is_empty() {
        return Err(ApiError::Invalid(
            "Syncthing Web 地址缺少主机名".to_string(),
        ));
    }
    let (host, port) = if let Some(inner) = host_port.strip_prefix('[') {
        if let Some(end) = inner.find(']') {
            let host = inner[..end].to_string();
            let port = inner[end + 1..]
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(80);
            (host, port)
        } else {
            (host_port.to_string(), 80)
        }
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        if let Ok(port) = p.parse::<u16>() {
            (h.to_string(), port)
        } else {
            (host_port.to_string(), 80)
        }
    } else {
        (host_port.to_string(), 80)
    };
    Ok(ParsedUrl {
        host,
        port,
        base_path,
    })
}

pub fn is_web_reachable(base_url: &str) -> bool {
    let Ok(parsed) = parse_http_url(base_url) else {
        return false;
    };
    let target = if parsed.host.contains(':') {
        format!("[{}]:{}", parsed.host, parsed.port)
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    let Ok(addrs) = target.to_socket_addrs() else {
        return false;
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(450)).is_ok() {
            return true;
        }
    }
    false
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>, ApiError> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&data[..pos]);
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(size_hex, 16) else {
            return Err(ApiError::Invalid(
                "Syncthing 响应 chunked 格式无效".to_string(),
            ));
        };
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            out.extend_from_slice(data);
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

fn http_call(
    endpoint: &SyncthingEndpoint,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout_ms: u64,
) -> Result<(u16, String), ApiError> {
    let parsed = parse_http_url(&endpoint.base_url)?;
    let addr_str = if parsed.host.contains(':') {
        format!("[{}]:{}", parsed.host, parsed.port)
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    let addrs: Vec<_> = addr_str
        .to_socket_addrs()
        .map_err(|e| ApiError::Connect(format!("解析地址失败：{e}")))?
        .collect();
    if addrs.is_empty() {
        return Err(ApiError::Connect("无法解析主机地址".to_string()));
    }
    let mut stream = None;
    let mut last_err = String::new();
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, Duration::from_millis(timeout_ms.min(2500))) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    let mut stream = stream.ok_or_else(|| ApiError::Connect(last_err))?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(timeout_ms)));

    let full_path = format!("{}{}", parsed.base_path.trim_end_matches('/'), path);
    let host_header = if parsed.port == 80 {
        parsed.host.clone()
    } else if parsed.host.contains(':') {
        format!("[{}]:{}", parsed.host, parsed.port)
    } else {
        format!("{}:{}", parsed.host, parsed.port)
    };
    let body_bytes = body.map(|b| b.as_bytes()).unwrap_or(&[]);
    let mut request = String::new();
    request.push_str(&format!(
        "{method} {full_path} HTTP/1.1\r\nHost: {host_header}\r\nX-API-Key: {}\r\nAccept: application/json\r\nConnection: close\r\n",
        endpoint.api_key
    ));
    if body.is_some() {
        request.push_str("Content-Type: application/json\r\n");
    }
    if !body_bytes.is_empty() || body.is_some() {
        request.push_str(&format!("Content-Length: {}\r\n", body_bytes.len()));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.write_all(body_bytes))
        .map_err(|e| ApiError::Connect(format!("发送请求失败：{e}")))?;
    let _ = stream.flush();

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > 8 * 1024 * 1024 {
                    return Err(ApiError::Invalid("Syncthing 响应过大".to_string()));
                }
            }
            Err(e) => {
                if raw.is_empty() {
                    return Err(ApiError::Connect(format!("读取响应失败：{e}")));
                }
                break;
            }
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| ApiError::Invalid("Syncthing 响应格式无效".to_string()))?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let body_raw = &raw[split + 4..];
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let mut chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            } else if key == "content-length" {
                content_length = val.parse::<usize>().ok();
            }
        }
    }
    let body_bytes = if chunked {
        decode_chunked(body_raw)?
    } else if let Some(len) = content_length {
        body_raw[..body_raw.len().min(len)].to_vec()
    } else {
        body_raw.to_vec()
    };
    let body_text = String::from_utf8_lossy(&body_bytes).to_string();
    if code == 401 || code == 403 {
        return Err(ApiError::Unauthorized(code));
    }
    if !(200..300).contains(&code) {
        return Err(ApiError::Http(code, body_text));
    }
    Ok((code, body_text))
}

fn api_get_json(endpoint: &SyncthingEndpoint, path: &str) -> Result<Value, ApiError> {
    let (_, body) = http_call(endpoint, "GET", path, None, 4000)?;
    serde_json::from_str(&body)
        .map_err(|e| ApiError::Invalid(format!("解析 Syncthing JSON 响应失败（{path}）：{e}")))
}

fn api_send_json(
    endpoint: &SyncthingEndpoint,
    method: &str,
    path: &str,
    payload: &Value,
) -> Result<(), ApiError> {
    let body = serde_json::to_string(payload)
        .map_err(|e| ApiError::Invalid(format!("序列化请求 JSON 失败：{e}")))?;
    http_call(endpoint, method, path, Some(&body), 5000)?;
    Ok(())
}

fn api_delete(endpoint: &SyncthingEndpoint, path: &str) -> Result<(), ApiError> {
    http_call(endpoint, "DELETE", path, None, 5000)?;
    Ok(())
}

fn percent_encode(input: &str) -> String {
    let mut out = String::new();
    for b in input.as_bytes() {
        let c = *b;
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b'~') {
            out.push(c as char);
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

fn ensure_api_key(endpoint: &SyncthingEndpoint) -> Result<(), String> {
    if endpoint.api_key.trim().is_empty() {
        return Err(
            "未读取到 Syncthing API Key：请检查 Syncthing 数据/配置目录下的 config.xml，或在本页「API Key」中手动填写后点击「应用」"
                .to_string(),
        );
    }
    Ok(())
}

fn require_self_device_id(endpoint: &SyncthingEndpoint) -> Result<String, ApiError> {
    let status = api_get_json(endpoint, "/rest/system/status")?;
    status
        .get("myID")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ApiError::Invalid("无法从 Syncthing 读取本机 Device ID".to_string()))
}

fn folder_type_label(raw: &str) -> (String, i32) {
    match raw {
        "sendreceive" => ("发送与接收".to_string(), 0),
        "sendonly" => ("仅发送".to_string(), 1),
        "receiveonly" => ("仅接收".to_string(), 2),
        "receiveencrypted" => ("仅接收（加密）".to_string(), 2),
        other => (other.to_string(), 0),
    }
}

fn folder_type_code_from_index(index: i32) -> &'static str {
    match index {
        1 => "sendonly",
        2 => "receiveonly",
        _ => "sendreceive",
    }
}

pub fn folder_type_str(code: i32) -> &'static str {
    folder_type_code_from_index(code)
}

fn folder_has_fast_preset(value: &Value) -> bool {
    let watcher = value
        .get("fsWatcherEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let delay = value
        .get("fsWatcherDelayS")
        .and_then(Value::as_u64)
        .unwrap_or(10);
    let ignore_delete = value
        .get("ignoreDelete")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let versioning = value
        .get("versioning")
        .and_then(|v| v.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("");
    watcher && delay <= 1 && !ignore_delete && versioning.is_empty()
}

fn folder_devices_from_json(value: &Value) -> Vec<String> {
    value
        .get("devices")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|d| d.get("deviceID").and_then(Value::as_str))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn short_device_id(id: &str) -> String {
    let clean = id.trim();
    if clean.chars().count() <= 14 {
        clean.to_string()
    } else {
        let head: String = clean.chars().take(7).collect();
        let tail: String = clean
            .chars()
            .rev()
            .take(4)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        format!("{head}…{tail}")
    }
}

fn device_display_name(id: &str, names: &std::collections::HashMap<String, String>) -> String {
    names
        .get(id)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| short_device_id(id))
}

fn default_pending_path(folder_id: &str) -> String {
    let base = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let safe_id: String = folder_id
        .chars()
        .map(|c| {
            if std::path::is_separator(c) || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    base.join("Syncthing")
        .join(if safe_id.trim().is_empty() {
            "folder"
        } else {
            safe_id.trim()
        })
        .to_string_lossy()
        .to_string()
}

fn parse_pending_devices(value: &Value) -> Vec<SyncthingPendingDevice> {
    let mut out = Vec::new();
    let Some(map) = value.as_object() else {
        return out;
    };
    for (device_id, item) in map {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let address = item
            .get("address")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let time = item
            .get("time")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        out.push(SyncthingPendingDevice {
            device_id: device_id.clone(),
            name: if name.is_empty() {
                short_device_id(device_id)
            } else {
                name
            },
            address,
            time,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn parse_pending_folders(
    value: &Value,
    names: &std::collections::HashMap<String, String>,
) -> Vec<SyncthingPendingFolder> {
    let mut out: Vec<SyncthingPendingFolder> = Vec::new();
    let mut push_item = |device_key: &str, folder_key: &str, item: &Value| {
        let folder_id = item
            .get("folderID")
            .and_then(Value::as_str)
            .or_else(|| item.get("folderId").and_then(Value::as_str))
            .unwrap_or(folder_key)
            .trim()
            .to_string();
        if folder_id.is_empty() {
            return;
        }
        let offered_by = item
            .get("offeredBy")
            .and_then(Value::as_str)
            .unwrap_or(device_key)
            .trim()
            .to_string();
        let offered_by = if offered_by.is_empty() {
            device_key.to_string()
        } else {
            offered_by
        };
        let label = item
            .get("folderLabel")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let label = if label.is_empty() {
            folder_id.clone()
        } else {
            label
        };
        let pf = SyncthingPendingFolder {
            device_id: device_key.to_string(),
            folder_id: folder_id.clone(),
            label,
            offered_name: device_display_name(&offered_by, names),
            offered_by,
            default_path: default_pending_path(&folder_id),
        };
        let key = pf.key();
        if !out.iter().any(|x| x.key() == key) {
            out.push(pf);
        }
    };
    let Some(map) = value.as_object() else {
        return out;
    };
    for (device_key, item) in map {
        match item {
            Value::Array(arr) => {
                for entry in arr {
                    push_item(device_key, "", entry);
                }
            }
            Value::Object(obj) => {
                for (folder_key, entry) in obj {
                    if entry.is_object() {
                        push_item(device_key, folder_key, entry);
                    }
                }
            }
            _ => {}
        }
    }
    out.sort_by(|a, b| a.folder_id.to_lowercase().cmp(&b.folder_id.to_lowercase()));
    out
}

fn short_status_error(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        "Syncthing 未返回具体错误原因".to_string()
    } else {
        truncate(&collapsed, 140)
    }
}

fn should_offer_marker_recovery(error_text: &str, folder_path: &str) -> bool {
    let lower = error_text.to_lowercase();
    lower.contains("folder marker missing")
        || (!folder_path.trim().is_empty()
            && !Path::new(folder_path.trim()).join(".stfolder").exists())
}

fn stfolder_path(folder_path: &Path) -> PathBuf {
    folder_path.join(".stfolder")
}

/// 为已存在的 `<folder_path>\.stfolder` 补齐 Windows「隐藏 + 系统」属性（保留原有属性，不调用 attrib.exe）。
/// 返回是否实际写入属性；`.stfolder` 不存在或已同时具备 `+h +s` 时返回 `Ok(false)`。
pub fn protect_stfolder(folder_path: &Path) -> Result<bool, String> {
    let marker = stfolder_path(folder_path);
    #[cfg(windows)]
    {
        use windows::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, FILE_FLAGS_AND_ATTRIBUTES,
            GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW,
        };
        use windows::core::HSTRING;
        let wide = HSTRING::from(marker.as_os_str());
        let attrs = unsafe { GetFileAttributesW(&wide) };
        if attrs == INVALID_FILE_ATTRIBUTES {
            return Ok(false);
        }
        let wanted = FILE_ATTRIBUTE_HIDDEN.0 | FILE_ATTRIBUTE_SYSTEM.0;
        if attrs & wanted == wanted {
            return Ok(false);
        }
        unsafe { SetFileAttributesW(&wide, FILE_FLAGS_AND_ATTRIBUTES(attrs | wanted)) }
            .map_err(|e| format!("设置 .stfolder 隐藏/系统属性失败：{e}"))?;
        Ok(true)
    }
    #[cfg(not(windows))]
    {
        let _ = &marker;
        Ok(false)
    }
}

/// 确保 `<folder_path>\.stfolder` 存在并具备隐藏 + 系统属性（新建文件夹 / 接受共享 / 一键恢复标记共用）。
pub fn ensure_stfolder(folder_path: &Path) -> Result<(), String> {
    fs::create_dir_all(folder_path)
        .map_err(|e| format!("创建同步文件夹 {} 失败：{e}", folder_path.display()))?;
    let marker = stfolder_path(folder_path);
    match fs::metadata(&marker) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(format!("{} 已存在但不是文件夹", marker.display())),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&marker)
                .map_err(|e| format!("创建 .stfolder 标记失败（{}）：{e}", marker.display()))?;
        }
        Err(err) => {
            return Err(format!(
                "检查 .stfolder 标记失败（{}）：{err}",
                marker.display()
            ));
        }
    }
    protect_stfolder(folder_path)?;
    Ok(())
}

/// 配置保存/接受共享成功后的标记保护：先等待 Syncthing 自建，极短等待后仍未生成则主动创建。
fn protect_or_create_stfolder_after_config(folder_path: &str) -> String {
    let trimmed = folder_path.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let path = Path::new(trimmed);
    let marker = stfolder_path(path);
    if marker.exists() {
        return match protect_stfolder(path) {
            Ok(_) => String::new(),
            Err(err) => format!("，但 .stfolder 属性保护失败：{err}"),
        };
    }
    for _ in 0..3 {
        std::thread::sleep(Duration::from_millis(80));
        if marker.exists() {
            return match protect_stfolder(path) {
                Ok(_) => String::new(),
                Err(err) => format!("，但 .stfolder 属性保护失败：{err}"),
            };
        }
    }
    match ensure_stfolder(path) {
        Ok(()) => String::new(),
        Err(err) => format!("，但 .stfolder 标记创建/保护失败：{err}"),
    }
}

pub fn fetch_snapshot(input: &SyncthingEndpointInput) -> SyncthingSnapshot {
    let endpoint = resolve_endpoint(input);
    let mut snap = SyncthingSnapshot {
        web_url: endpoint.base_url.clone(),
        config_xml: endpoint
            .config_xml
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default(),
        ..Default::default()
    };

    if !is_web_reachable(&endpoint.base_url) {
        snap.conn_state = ServiceConnState::NotRunning;
        snap.status_text = "未启动".to_string();
        snap.message = if endpoint.api_key.trim().is_empty() {
            "未检测到运行中的 Syncthing Web 服务；可点击「启动」在后台拉起本地 syncthing.exe"
                .to_string()
        } else {
            "未检测到运行中的 Syncthing Web 服务；可点击「启动」或「打开 Web 管理页」".to_string()
        };
        return snap;
    }
    if let Err(err) = ensure_api_key(&endpoint) {
        snap.conn_state = ServiceConnState::ConnectionFailed;
        snap.status_text = "连接失败".to_string();
        snap.message = err;
        return snap;
    }

    let status = match api_get_json(&endpoint, "/rest/system/status") {
        Ok(v) => v,
        Err(err) => {
            snap.conn_state = match err {
                ApiError::Connect(_) => ServiceConnState::NotRunning,
                _ => ServiceConnState::ConnectionFailed,
            };
            snap.status_text = if snap.conn_state == ServiceConnState::NotRunning {
                "未启动".to_string()
            } else {
                "连接失败".to_string()
            };
            snap.message = err.to_string();
            return snap;
        }
    };
    snap.version = status
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    snap.device_id = status
        .get("myID")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();

    let devices_json = match api_get_json(&endpoint, "/rest/config/devices") {
        Ok(v) => v,
        Err(err) => {
            snap.conn_state = ServiceConnState::ConnectionFailed;
            snap.status_text = "连接失败".to_string();
            snap.message = format!("读取已配对设备失败：{err}");
            return snap;
        }
    };
    let connections_json =
        api_get_json(&endpoint, "/rest/system/connections").unwrap_or(Value::Null);

    let mut names: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if let Some(arr) = devices_json.as_array() {
        for dev in arr {
            let id = dev
                .get("deviceID")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if id.is_empty() {
                continue;
            }
            let name = dev
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            names.insert(id.to_string(), name);
        }
    }

    // 已配对设备及在线状态
    if let Some(arr) = devices_json.as_array() {
        for dev in arr {
            let id = dev
                .get("deviceID")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() {
                continue;
            }
            let is_self = !snap.device_id.is_empty() && id.eq_ignore_ascii_case(&snap.device_id);
            let configured_name = dev
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let name = if is_self && configured_name.is_empty() {
                "本机".to_string()
            } else if configured_name.is_empty() {
                short_device_id(&id)
            } else {
                configured_name
            };
            let conn = connections_json.get("connections").and_then(|c| c.get(&id));
            let connected = conn
                .and_then(|c| c.get("connected"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let conn_paused = conn
                .and_then(|c| c.get("paused"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let (status_label, online, status_tone) = if is_self {
                ("本机".to_string(), true, 1)
            } else if connected && conn_paused {
                ("已暂停".to_string(), false, 2)
            } else if connected {
                ("在线".to_string(), true, 1)
            } else {
                ("离线".to_string(), false, 0)
            };
            snap.devices.push(SyncthingDeviceInfo {
                device_id: id,
                name,
                status_label,
                online,
                is_self,
                status_tone,
            });
        }
    }

    // 同步文件夹 + 实时 db 状态
    match api_get_json(&endpoint, "/rest/config/folders") {
        Ok(folders_json) => {
            if let Some(arr) = folders_json.as_array() {
                for folder in arr {
                    let id = folder
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if id.is_empty() {
                        continue;
                    }
                    let label = folder
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let label = if label.is_empty() { id.clone() } else { label };
                    let path = folder
                        .get("path")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let type_raw = folder
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("sendreceive");
                    let (type_label, type_code) = folder_type_label(type_raw);
                    let paused = folder
                        .get("paused")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let device_ids = folder_devices_from_json(folder);
                    let remote_names: Vec<String> = device_ids
                        .iter()
                        .filter(|d| !d.eq_ignore_ascii_case(&snap.device_id))
                        .map(|d| device_display_name(d, &names))
                        .collect();
                    let devices_label = if remote_names.is_empty() {
                        "仅本机".to_string()
                    } else {
                        remote_names.join("、")
                    };
                    // 每次刷新/加载文件夹列表时静默补齐 .stfolder 的隐藏+系统属性（已具备时内部跳过，不重复写入）
                    if !path.trim().is_empty() {
                        let _ = protect_stfolder(Path::new(path.trim()));
                    }
                    let mut error_detail = String::new();
                    let marker_missing_local = !path.trim().is_empty()
                        && !Path::new(path.trim()).join(".stfolder").exists();
                    let mut can_recover_marker = false;
                    let (state_label, state_tone) = if paused {
                        ("已暂停".to_string(), 2)
                    } else {
                        match api_get_json(
                            &endpoint,
                            &format!("/rest/db/status?folder={}", percent_encode(&id)),
                        ) {
                            Ok(db) => {
                                let state = db
                                    .get("state")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_lowercase();
                                if state == "idle" || state.starts_with("idle") {
                                    ("空闲".to_string(), 0)
                                } else if state.contains("scan") || state.contains("sync") {
                                    ("同步中".to_string(), 1)
                                } else if state.contains("error") {
                                    let reason_raw =
                                        db.get("error").and_then(Value::as_str).unwrap_or("");
                                    error_detail = short_status_error(reason_raw);
                                    can_recover_marker =
                                        should_offer_marker_recovery(reason_raw, &path);
                                    ("异常".to_string(), 3)
                                } else if state.contains("pause") {
                                    ("已暂停".to_string(), 2)
                                } else if state.is_empty() {
                                    ("空闲".to_string(), 0)
                                } else {
                                    (state, 3)
                                }
                            }
                            Err(err) => {
                                error_detail = format!(
                                    "读取同步状态失败：{}",
                                    truncate(&err.to_string(), 120)
                                );
                                ("异常".to_string(), 3)
                            }
                        }
                    };
                    // 本地 .stfolder 缺失时也提供「恢复标记」入口（即使 Syncthing 尚未进入 error 态）
                    if !paused && marker_missing_local {
                        can_recover_marker = true;
                    }
                    snap.folders.push(SyncthingFolderInfo {
                        id,
                        label,
                        path,
                        type_label,
                        type_code,
                        state_label,
                        state_tone,
                        paused,
                        devices_label,
                        device_ids,
                        preset_ok: folder_has_fast_preset(folder),
                        ignore_delete: folder
                            .get("ignoreDelete")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        error_detail,
                        can_recover_marker,
                    });
                }
            }
        }
        Err(err) => {
            snap.conn_state = ServiceConnState::ConnectionFailed;
            snap.status_text = "连接失败".to_string();
            snap.message = format!("读取同步文件夹失败：{err}");
            return snap;
        }
    }

    if let Ok(v) = api_get_json(&endpoint, "/rest/cluster/pending/devices") {
        snap.pending_devices = parse_pending_devices(&v);
    }
    if let Ok(v) = api_get_json(&endpoint, "/rest/cluster/pending/folders") {
        snap.pending_folders = parse_pending_folders(&v, &names);
    }

    snap.conn_state = ServiceConnState::Running;
    snap.status_text = if snap.version.is_empty() {
        "运行中".to_string()
    } else {
        format!("运行中 · v{}", snap.version)
    };
    snap
}

fn build_fresh_folder_payload(
    id: &str,
    label: &str,
    path: &str,
    folder_type: &str,
    device_ids: &[String],
    self_id: &str,
    fast_preset: bool,
    ignore_delete: bool,
) -> Value {
    let mut devices: Vec<Value> = vec![json!({ "deviceID": self_id })];
    for dev in device_ids {
        let trimmed = dev.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(self_id) {
            continue;
        }
        if !devices
            .iter()
            .any(|d| d.get("deviceID").and_then(Value::as_str) == Some(trimmed))
        {
            devices.push(json!({ "deviceID": trimmed }));
        }
    }
    json!({
        "id": id,
        "label": label,
        "path": path,
        "type": folder_type,
        "devices": devices,
        "rescanIntervalS": 3600,
        "fsWatcherEnabled": true,
        "fsWatcherDelayS": if fast_preset { 1 } else { 10 },
        "ignoreDelete": ignore_delete,
        "versioning": { "type": "" },
        "paused": false,
        "ignorePerms": false,
        "autoNormalize": true,
        "copyOwnershipFromParent": false,
        "markerName": ".stfolder",
        "weakHashThresholdPct": 25,
        "disableTempIndexes": false,
        "order": "random",
        "caseSensitiveFS": false,
        "maxConflicts": 10
    })
}

fn apply_fast_preset_to_value(folder: &mut Value) {
    if let Some(obj) = folder.as_object_mut() {
        obj.insert("type".to_string(), json!("sendreceive"));
        obj.insert("fsWatcherEnabled".to_string(), json!(true));
        obj.insert("fsWatcherDelayS".to_string(), json!(1));
        obj.insert("ignoreDelete".to_string(), json!(false));
        match obj.get_mut("versioning") {
            Some(Value::Object(ver)) => {
                ver.insert("type".to_string(), json!(""));
            }
            _ => {
                obj.insert("versioning".to_string(), json!({ "type": "" }));
            }
        }
    }
}

fn validate_folder_input(id: &str, path: &str) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err("Folder ID 不能为空".to_string());
    }
    if id
        .chars()
        .any(|c| c.is_whitespace() || c == '/' || c == '\\')
    {
        return Err("Folder ID 不能包含空白或路径分隔符".to_string());
    }
    if path.trim().is_empty() {
        return Err("本地路径不能为空".to_string());
    }
    Ok(())
}

fn validate_device_id(device_id: &str) -> Result<(), String> {
    let id = device_id.trim();
    if id.is_empty() {
        return Err("Device ID 不能为空".to_string());
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || id.len() < 8 {
        return Err("Device ID 格式无效：应为 Syncthing 设备 ID（字母、数字和连字符）".to_string());
    }
    Ok(())
}

/// 执行配置修改类 REST 操作（后台线程调用）。成功返回中文提示。
pub fn execute_command(
    input: &SyncthingEndpointInput,
    cmd: &SyncthingCommand,
) -> Result<String, String> {
    let endpoint = resolve_endpoint(input);
    if !is_web_reachable(&endpoint.base_url) {
        return Err("Syncthing Web 接口不可达，请先启动 Syncthing".to_string());
    }
    ensure_api_key(&endpoint)?;
    match cmd {
        SyncthingCommand::ScanFolder(id) => {
            http_call(
                &endpoint,
                "POST",
                &format!("/rest/db/scan?folder={}", percent_encode(id)),
                None,
                30000,
            )
            .map_err(|e| e.to_string())?;
            Ok(format!("已触发文件夹「{id}」立即重扫"))
        }
        SyncthingCommand::SetFolderPaused { id, paused } => {
            let mut folder = api_get_json(
                &endpoint,
                &format!("/rest/config/folders/{}", percent_encode(id)),
            )
            .map_err(|e| e.to_string())?;
            let Some(obj) = folder.as_object_mut() else {
                return Err("Syncthing 返回的文件夹配置格式无效".to_string());
            };
            obj.insert("paused".to_string(), json!(paused));
            api_send_json(
                &endpoint,
                "PUT",
                &format!("/rest/config/folders/{}", percent_encode(id)),
                &folder,
            )
            .map_err(|e| e.to_string())?;
            Ok(if *paused {
                format!("已暂停文件夹「{id}」")
            } else {
                format!("已恢复文件夹「{id}」")
            })
        }
        SyncthingCommand::RemoveFolder(id) => {
            api_delete(
                &endpoint,
                &format!("/rest/config/folders/{}", percent_encode(id)),
            )
            .map_err(|e| e.to_string())?;
            Ok(format!(
                "已从 Syncthing 配置移除文件夹「{id}」（磁盘文件未删除）"
            ))
        }
        SyncthingCommand::ApplyFastPreset(id) => {
            let mut folder = api_get_json(
                &endpoint,
                &format!("/rest/config/folders/{}", percent_encode(id)),
            )
            .map_err(|e| e.to_string())?;
            apply_fast_preset_to_value(&mut folder);
            api_send_json(
                &endpoint,
                "PUT",
                &format!("/rest/config/folders/{}", percent_encode(id)),
                &folder,
            )
            .map_err(|e| e.to_string())?;
            Ok(format!("已为「{id}」应用极速双向同步预设"))
        }
        SyncthingCommand::SaveFolder(draft) => {
            let id = draft.id.trim();
            let label = draft.label.trim();
            let label = if label.is_empty() { id } else { label };
            let path = draft.path.trim();
            validate_folder_input(id, path)?;
            let self_id = require_self_device_id(&endpoint).map_err(|e| e.to_string())?;
            // 编辑态勾选极速预设时仍尊重表单选择的类型；「一键应用」按钮会强制 sendreceive
            let fast_selected = draft.fast_preset;
            let folder_type = if fast_selected {
                "sendreceive"
            } else {
                draft.folder_type.as_str()
            };
            if draft.editing {
                let key = if draft.original_id.trim().is_empty() {
                    id
                } else {
                    draft.original_id.trim()
                };
                let mut folder = api_get_json(
                    &endpoint,
                    &format!("/rest/config/folders/{}", percent_encode(key)),
                )
                .map_err(|e| e.to_string())?;
                let Some(obj) = folder.as_object_mut() else {
                    return Err("Syncthing 返回的文件夹配置格式无效".to_string());
                };
                obj.insert("label".to_string(), json!(label));
                obj.insert("path".to_string(), json!(path));
                obj.insert("type".to_string(), json!(folder_type));
                let mut devices: Vec<Value> = vec![json!({ "deviceID": self_id })];
                for dev in &draft.device_ids {
                    let trimmed = dev.trim();
                    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(&self_id) {
                        continue;
                    }
                    if !devices
                        .iter()
                        .any(|d| d.get("deviceID").and_then(Value::as_str) == Some(trimmed))
                    {
                        devices.push(json!({ "deviceID": trimmed }));
                    }
                }
                obj.insert("devices".to_string(), json!(devices));
                obj.insert(
                    "ignoreDelete".to_string(),
                    json!(draft.ignore_delete && !draft.fast_preset),
                );
                if draft.fast_preset {
                    obj.insert("fsWatcherEnabled".to_string(), json!(true));
                    obj.insert("fsWatcherDelayS".to_string(), json!(1));
                    obj.insert("ignoreDelete".to_string(), json!(false));
                    match obj.get_mut("versioning") {
                        Some(Value::Object(ver)) => {
                            ver.insert("type".to_string(), json!(""));
                        }
                        _ => {
                            obj.insert("versioning".to_string(), json!({ "type": "" }));
                        }
                    }
                }
                api_send_json(
                    &endpoint,
                    "PUT",
                    &format!("/rest/config/folders/{}", percent_encode(key)),
                    &folder,
                )
                .map_err(|e| e.to_string())?;
                let marker_note = protect_or_create_stfolder_after_config(path);
                Ok(format!("已保存文件夹「{label}」{marker_note}"))
            } else {
                let existing =
                    api_get_json(&endpoint, "/rest/config/folders").map_err(|e| e.to_string())?;
                if existing
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .any(|f| f.get("id").and_then(Value::as_str) == Some(id))
                    })
                    .unwrap_or(false)
                {
                    return Err(format!("Folder ID「{id}」已存在，请修改 Folder ID"));
                }
                let payload = build_fresh_folder_payload(
                    id,
                    label,
                    path,
                    folder_type,
                    &draft.device_ids,
                    &self_id,
                    draft.fast_preset,
                    draft.ignore_delete && !draft.fast_preset,
                );
                api_send_json(&endpoint, "POST", "/rest/config/folders", &payload)
                    .map_err(|e| e.to_string())?;
                let marker_note = protect_or_create_stfolder_after_config(path);
                Ok(format!("已添加文件夹「{label}」{marker_note}"))
            }
        }
        SyncthingCommand::AddDevice { device_id, name } => {
            validate_device_id(device_id)?;
            let id = device_id.trim();
            let self_id = require_self_device_id(&endpoint).map_err(|e| e.to_string())?;
            if id.eq_ignore_ascii_case(&self_id) {
                return Err("不能添加本机 Device ID 为远程设备".to_string());
            }
            let existing =
                api_get_json(&endpoint, "/rest/config/devices").map_err(|e| e.to_string())?;
            if existing
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .any(|d| d.get("deviceID").and_then(Value::as_str) == Some(id))
                })
                .unwrap_or(false)
            {
                return Err(format!(
                    "设备「{}」已在已配对设备列表中",
                    short_device_id(id)
                ));
            }
            let payload = build_fresh_device_payload(id, name.trim(), &[]);
            api_send_json(&endpoint, "POST", "/rest/config/devices", &payload)
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "已添加设备「{}」",
                if name.trim().is_empty() {
                    short_device_id(id)
                } else {
                    name.trim().to_string()
                }
            ))
        }
        SyncthingCommand::RemoveDevice(id) => {
            let self_id = require_self_device_id(&endpoint).map_err(|e| e.to_string())?;
            if id.eq_ignore_ascii_case(&self_id) {
                return Err("不能移除本机设备".to_string());
            }
            api_delete(
                &endpoint,
                &format!("/rest/config/devices/{}", percent_encode(id)),
            )
            .map_err(|e| e.to_string())?;
            Ok(format!("已移除设备「{}」", short_device_id(id)))
        }
        SyncthingCommand::AcceptPendingDevice {
            device_id,
            name,
            address,
        } => {
            validate_device_id(device_id)?;
            let id = device_id.trim();
            let self_id = require_self_device_id(&endpoint).map_err(|e| e.to_string())?;
            if id.eq_ignore_ascii_case(&self_id) {
                return Err("不能接受本机 Device ID".to_string());
            }
            let existing =
                api_get_json(&endpoint, "/rest/config/devices").map_err(|e| e.to_string())?;
            let already_configured = existing
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .any(|d| d.get("deviceID").and_then(Value::as_str) == Some(id))
                })
                .unwrap_or(false);
            if !already_configured {
                let addresses: Vec<String> = if address.trim().is_empty() {
                    vec!["dynamic".to_string()]
                } else {
                    let addr = address.trim();
                    if addr.contains("://") {
                        vec![addr.to_string()]
                    } else {
                        vec![format!("tcp://{addr}")]
                    }
                };
                let payload = build_fresh_device_payload(id, name.trim(), &addresses);
                api_send_json(&endpoint, "POST", "/rest/config/devices", &payload)
                    .map_err(|e| e.to_string())?;
            }
            let _ = api_delete(
                &endpoint,
                &format!(
                    "/rest/cluster/pending/devices?device={}",
                    percent_encode(id)
                ),
            );
            Ok(format!(
                "已接受设备「{}」",
                if name.trim().is_empty() {
                    short_device_id(id)
                } else {
                    name.trim().to_string()
                }
            ))
        }
        SyncthingCommand::IgnorePendingDevice(id) => {
            api_delete(
                &endpoint,
                &format!(
                    "/rest/cluster/pending/devices?device={}",
                    percent_encode(id)
                ),
            )
            .map_err(|e| e.to_string())?;
            Ok("已忽略待确认设备请求".to_string())
        }
        SyncthingCommand::AcceptPendingFolder {
            device_id,
            folder_id,
            label,
            path,
        } => {
            let path = path.trim();
            if path.is_empty() {
                return Err("请先为待接收文件夹选择本地保存路径".to_string());
            }
            validate_folder_input(folder_id, path)?;
            let self_id = require_self_device_id(&endpoint).map_err(|e| e.to_string())?;
            let existing =
                api_get_json(&endpoint, "/rest/config/folders").map_err(|e| e.to_string())?;
            if existing
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .any(|f| f.get("id").and_then(Value::as_str) == Some(folder_id.as_str()))
                })
                .unwrap_or(false)
            {
                return Err(format!(
                    "Folder ID「{folder_id}」已存在，请先在 Syncthing 中处理冲突或忽略该请求"
                ));
            }
            let label = if label.trim().is_empty() {
                folder_id.as_str()
            } else {
                label.trim()
            };
            let payload = build_fresh_folder_payload(
                folder_id,
                label,
                path,
                "sendreceive",
                &[device_id.clone()],
                &self_id,
                true,
                false,
            );
            api_send_json(&endpoint, "POST", "/rest/config/folders", &payload)
                .map_err(|e| e.to_string())?;
            let _ = api_delete(
                &endpoint,
                &format!(
                    "/rest/cluster/pending/folders?device={}&folder={}",
                    percent_encode(device_id),
                    percent_encode(folder_id)
                ),
            );
            let marker_note = protect_or_create_stfolder_after_config(path);
            Ok(format!(
                "已接受文件夹共享「{label}」并套用极速双向同步预设{marker_note}"
            ))
        }
        SyncthingCommand::IgnorePendingFolder {
            device_id,
            folder_id,
        } => {
            api_delete(
                &endpoint,
                &format!(
                    "/rest/cluster/pending/folders?device={}&folder={}",
                    percent_encode(device_id),
                    percent_encode(folder_id)
                ),
            )
            .map_err(|e| e.to_string())?;
            Ok("已忽略待接收文件夹请求".to_string())
        }
        SyncthingCommand::RecoverFolderMarker { id } => {
            let folder = api_get_json(
                &endpoint,
                &format!("/rest/config/folders/{}", percent_encode(id)),
            )
            .map_err(|e| e.to_string())?;
            let path = folder
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if path.is_empty() {
                return Err("无法读取该文件夹的本地路径，请检查 Syncthing 配置".to_string());
            }
            ensure_stfolder(Path::new(path))?;
            http_call(
                &endpoint,
                "POST",
                &format!("/rest/db/scan?folder={}", percent_encode(id)),
                None,
                30000,
            )
            .map_err(|e| format!(".stfolder 标记已恢复，但触发重扫失败：{e}"))?;
            let label = folder
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            Ok(format!(
                "已恢复「{}」的 .stfolder 标记（隐藏 + 系统属性）并触发重扫",
                if label.is_empty() { id.as_str() } else { label }
            ))
        }
    }
}

fn build_fresh_device_payload(device_id: &str, name: &str, addresses: &[String]) -> Value {
    let addresses: Vec<String> = if addresses.is_empty() {
        vec!["dynamic".to_string()]
    } else {
        addresses.to_vec()
    };
    json!({
        "deviceID": device_id,
        "name": name,
        "addresses": addresses,
        "compression": "metadata",
        "certName": "",
        "introducer": false,
        "skipIntroductionRemovals": false,
        "introducedBy": "",
        "paused": false,
        "allowedNetworks": [],
        "autoAcceptFolders": false,
        "maxSendKbps": 0,
        "maxRecvKbps": 0,
        "ignoredFolders": [],
        "maxRequestKiB": 0,
        "untrusted": false,
        "remoteGUIPort": 0
    })
}

/// 通过 REST `/rest/system/shutdown` 请求 Syncthing 优雅退出，并等待端口关闭（后台线程调用）。
pub fn request_shutdown(input: &SyncthingEndpointInput) -> Result<String, String> {
    let endpoint = resolve_endpoint(input);
    if !is_web_reachable(&endpoint.base_url) {
        return Ok("Syncthing 未运行".to_string());
    }
    ensure_api_key(&endpoint)?;
    let _ = http_call(&endpoint, "POST", "/rest/system/shutdown", None, 3000);
    let deadline = Instant::now() + Duration::from_millis(2600);
    loop {
        if !is_web_reachable(&endpoint.base_url) {
            return Ok("Syncthing 已停止".to_string());
        }
        if Instant::now() >= deadline {
            return Err("Syncthing 未在预期时间内退出，请稍后重试或检查进程".to_string());
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// 把本机 Device ID 渲染成二维码位图（RGBA8）：白底黑码，4 模块静区，每模块 6px。
/// 纯本地生成，不依赖 Syncthing Web 接口版本的 `/qr/` 端点，也不发起网络请求。
pub fn render_device_id_qr(text: &str) -> Result<(usize, usize, Vec<u8>), String> {
    let code = qrcode::QrCode::new(text.as_bytes()).map_err(|e| format!("生成二维码失败：{e}"))?;
    let modules = code.width();
    let colors = code.to_colors();
    let scale = 6usize;
    let quiet = 4usize;
    let side = (modules + quiet * 2) * scale;
    let mut rgba = vec![255u8; side * side * 4];
    for (idx, color) in colors.iter().enumerate() {
        if !matches!(color, qrcode::Color::Dark) {
            continue;
        }
        let mx = idx % modules;
        let my = idx / modules;
        let x0 = (mx + quiet) * scale;
        let y0 = (my + quiet) * scale;
        for y in y0..(y0 + scale).min(side) {
            for x in x0..(x0 + scale).min(side) {
                let off = (y * side + x) * 4;
                rgba[off] = 0;
                rgba[off + 1] = 0;
                rgba[off + 2] = 0;
                rgba[off + 3] = 255;
            }
        }
    }
    Ok((side, side, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_xml_fields() {
        let xml = "<config><gui enabled=\"true\"><address>127.0.0.1:8384</address></gui><apikey>secretKEY123</apikey></config>";
        let (key, addr) = extract_config_xml_fields(xml);
        assert_eq!(key.as_deref(), Some("secretKEY123"));
        assert_eq!(addr.as_deref(), Some("127.0.0.1:8384"));
        assert_eq!(
            address_to_url("0.0.0.0:8385").as_deref(),
            Some("http://127.0.0.1:8385")
        );
    }

    #[test]
    fn encodes_query_values() {
        assert_eq!(percent_encode("a b/c?d"), "a%20b%2Fc%3Fd");
    }

    #[test]
    fn decodes_chunked_body() {
        let raw = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        assert_eq!(decode_chunked(raw).unwrap(), b"Wikipedia");
    }

    #[test]
    fn parses_both_pending_folder_shapes() {
        let names = std::collections::HashMap::new();
        let v = json!({
            "DEV1": [{ "folderID": "photos", "folderLabel": "照片", "offeredBy": "DEV1", "time": "2026-01-01" }],
            "DEV2": { "docs": { "time": "2026-01-02" } }
        });
        let list = parse_pending_folders(&v, &names);
        assert_eq!(list.len(), 2);
        assert!(
            list.iter()
                .any(|p| p.folder_id == "photos" && p.label == "照片")
        );
        assert!(list.iter().any(|p| p.folder_id == "docs"));
    }

    #[test]
    fn fast_preset_payload_matches_spec() {
        let payload = build_fresh_folder_payload(
            "photos",
            "照片",
            "D:\\Sync\\photos",
            "sendreceive",
            &["REMOTE1".to_string()],
            "SELF",
            true,
            false,
        );
        assert_eq!(payload["fsWatcherEnabled"], json!(true));
        assert_eq!(payload["fsWatcherDelayS"], json!(1));
        assert_eq!(payload["ignoreDelete"], json!(false));
        assert_eq!(payload["versioning"]["type"], json!(""));
        assert_eq!(payload["devices"].as_array().unwrap().len(), 2);
        assert!(folder_has_fast_preset(&payload));
    }
}
