//! 零黑框「发送到手机」：原生 Rust 调用 `kdeconnect-cli`（`CREATE_NO_WINDOW` + UTF-8 管道），
//! 完全替代会闪黑框的 `.bat`；同时提供设置窗口 KDE Connect 设备异步懒加载所需的探测与列表接口。
//!
//! - 支持命令行模式：`md3-notify.exe --send <file>`（右键「发送到手机」快捷方式由安装器创建）
//! - 自动兼容 Store 版 KDE Connect 的 `%LOCALAPPDATA%\Microsoft\WindowsApps` 别名路径
//! - 所有子进程均带 `CREATE_NO_WINDOW`，不会出现控制台黑框

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KdeDevice {
    pub name: String,
    pub id: String,
    /// 由 `--list-devices` 与 `--list-available` 交叉判定的在线状态
    pub online: bool,
}

#[derive(Debug, Clone)]
pub struct SendReport {
    pub title: String,
    pub body: String,
    /// 未配置或配置设备离线时自动选中的设备（用于回写默认 DeviceId / DeviceLabel）
    pub auto_device: Option<(String, String)>,
}

#[derive(Debug)]
struct CliOutput {
    success: bool,
    stdout: String,
    stderr: String,
    code: Option<i32>,
}

impl CliOutput {
    fn error_text(&self) -> String {
        if !self.stderr.is_empty() {
            self.stderr.clone()
        } else if !self.stdout.is_empty() {
            self.stdout.clone()
        } else {
            format!(
                "退出码 {}",
                self.code.map(|c| c.to_string()).unwrap_or_else(|| "未知".to_string())
            )
        }
    }
}

fn configure_no_window(cmd: &mut Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn candidate_exists(path: &Path) -> bool {
    path.exists() || path.is_file()
}

/// 查找 `kdeconnect-cli`：
/// `PATH` → `%LOCALAPPDATA%\Microsoft\WindowsApps`（Store 版应用执行别名）→ 常见安装目录。
#[allow(dead_code)]
pub fn resolve_kdeconnect_cli() -> Option<PathBuf> {
    resolve_kdeconnect_cli_with("")
}

/// 解析 `kdeconnect-cli`：配置路径非空时优先且严格使用该路径；留空时自动检测
/// PATH → `%LOCALAPPDATA%\Microsoft\WindowsApps`（Store 别名）→ 常见安装目录。
pub fn resolve_kdeconnect_cli_with(configured: &str) -> Option<PathBuf> {
    let configured = configured.trim().trim_matches('"').trim();
    if !configured.is_empty() {
        let direct = PathBuf::from(configured);
        if candidate_exists(&direct) && direct.is_file() {
            return Some(direct);
        }
        if direct.is_dir() {
            for name in ["kdeconnect-cli.exe", "kdeconnect-cli"] {
                let c = direct.join(name);
                if candidate_exists(&c) {
                    return Some(c);
                }
            }
        }
        return None;
    }
    let names = ["kdeconnect-cli.exe", "kdeconnect-cli"];
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for name in names {
                let candidate = dir.join(name);
                if candidate_exists(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    // Microsoft Store 版 KDE Connect 的 CLI 别名位于用户级 WindowsApps 目录
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
        let local_root = PathBuf::from(local_appdata);
        let windows_apps = local_root.join("Microsoft").join("WindowsApps");
        for name in names {
            let candidate = windows_apps.join(name);
            if candidate_exists(&candidate) {
                return Some(candidate);
            }
        }
        if let Ok(entries) = fs::read_dir(&windows_apps) {
            for entry in entries.flatten() {
                let file_name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if file_name.starts_with("kdeconnect-cli")
                    && (file_name.ends_with(".exe") || !file_name.contains('.'))
                {
                    let candidate = entry.path();
                    if candidate_exists(&candidate) {
                        return Some(candidate);
                    }
                }
            }
        }

        let programs = local_root.join("Programs");
        for rel in [
            "KDE Connect\\bin\\kdeconnect-cli.exe",
            "KDE Connect\\kdeconnect-cli.exe",
            "KDE\\KDE Connect\\bin\\kdeconnect-cli.exe",
        ] {
            let candidate = programs.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(var) {
            let root = PathBuf::from(root);
            for rel in [
                "KDE Connect\\bin\\kdeconnect-cli.exe",
                "KDE Connect\\kdeconnect-cli.exe",
                "KDE\\KDE Connect\\bin\\kdeconnect-cli.exe",
            ] {
                let candidate = root.join(rel);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

fn run_kde_cli(cli: &Path, args: &[String]) -> Result<CliOutput, String> {
    let mut cmd = Command::new(cli);
    cmd.args(args.iter().map(OsStr::new));
    configure_no_window(&mut cmd);
    let output = cmd
        .output()
        .map_err(|e| format!("无法执行 kdeconnect-cli（{}）：{e}", cli.display()))?;
    Ok(CliOutput {
        success: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        code: output.status.code(),
    })
}

/// 解析单行 `- 设备名: 设备ID (状态文字)`：对齐中文 Windows 兼容正则
/// `^\s*-\s+(.+?):\s+([0-9a-fA-F]{16,}|[0-9A-Za-z_\-]{12,})\b`，不依赖英文状态词。
fn parse_device_line(raw_line: &str) -> Option<(KdeDevice, Option<bool>)> {
    let line = raw_line.trim();
    if line.is_empty() {
        return None;
    }
    let rest = line.strip_prefix('-')?.trim_start();
    if rest.is_empty() {
        return None;
    }
    for (colon_idx, ch) in rest.char_indices() {
        if ch != ':' {
            continue;
        }
        let name = rest[..colon_idx].trim();
        if name.is_empty() {
            continue;
        }
        let after = rest[colon_idx + 1..].trim_start();
        let token_len = after
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
            .count();
        if token_len < 12 {
            continue;
        }
        let id = &after[..token_len];
        // 第一分支 16+ 位十六进制；第二分支 12+ 位字母数字/下划线/连字符（并集等价于后者）
        if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            continue;
        }
        let tail = after[token_len..].trim().to_ascii_lowercase();
        let online_hint = if tail.contains("unreachable")
            || tail.contains("offline")
            || tail.contains("离线")
            || tail.contains("不可达")
            || tail.contains("未连接")
        {
            Some(false)
        } else if tail.contains("reachable")
            || tail.contains("online")
            || tail.contains("在线")
            || tail.contains("connected")
            || tail.contains("已连接")
        {
            Some(true)
        } else {
            None
        };
        return Some((
            KdeDevice {
                name: name.to_string(),
                id: id.to_ascii_lowercase(),
                online: false,
            },
            online_hint,
        ));
    }
    None
}

fn parse_devices_with_hints(stdout: &str) -> Vec<(KdeDevice, Option<bool>)> {
    let mut out: Vec<(KdeDevice, Option<bool>)> = Vec::new();
    for raw_line in stdout.lines() {
        let Some(parsed) = parse_device_line(raw_line) else {
            continue;
        };
        if !out.iter().any(|(d, _)| d.id.eq_ignore_ascii_case(&parsed.0.id)) {
            out.push(parsed);
        }
    }
    out
}

#[cfg(test)]
fn parse_devices(stdout: &str, skip_unreachable: bool) -> Vec<KdeDevice> {
    let mut devices: Vec<KdeDevice> = Vec::new();
    for (dev, hint) in parse_devices_with_hints(stdout) {
        if skip_unreachable && hint == Some(false) {
            continue;
        }
        devices.push(dev);
    }
    devices
}

/// 执行 `--list-devices` 与 `--list-available` 并交叉判定每台已配对设备的在线/离线状态。
fn query_kde_devices(cli: &Path) -> Result<Vec<KdeDevice>, String> {
    let paired_out = run_kde_cli(cli, &["--list-devices".to_string()])?;
    let available_out = run_kde_cli(cli, &["--list-available".to_string()]).ok();
    let available_ids: Vec<String> = available_out
        .as_ref()
        .filter(|o| o.success)
        .map(|o| {
            parse_devices_with_hints(&o.stdout)
                .into_iter()
                .map(|(d, _)| d.id)
                .collect()
        })
        .unwrap_or_default();

    let mut result: Vec<KdeDevice> = Vec::new();
    if paired_out.success {
        for (mut dev, hint) in parse_devices_with_hints(&paired_out.stdout) {
            let in_available = available_ids
                .iter()
                .any(|id| id.eq_ignore_ascii_case(&dev.id));
            dev.online = in_available || hint.unwrap_or(false);
            result.push(dev);
        }
    }
    // `--list-devices` 无结果或失败时，用 `--list-available` 的条目兜底
    if result.is_empty() {
        if let Some(avail) = available_out.filter(|o| o.success) {
            for (mut dev, _) in parse_devices_with_hints(&avail.stdout) {
                dev.online = true;
                result.push(dev);
            }
        }
    }
    if result.is_empty() && !paired_out.success {
        return Err(format!(
            "kdeconnect-cli --list-devices 失败：{}",
            paired_out.error_text()
        ));
    }
    // 在线设备优先，其余保持输出顺序
    result.sort_by_key(|d| if d.online { 0 } else { 1 });
    Ok(result)
}

/// 供设置窗口 KDE Connect 标签页在后台线程调用：异步懒加载设备列表。
#[allow(dead_code)]
pub fn list_kde_devices() -> Result<Vec<KdeDevice>, String> {
    list_kde_devices_with("")
}

pub fn list_kde_devices_with(cli_path: &str) -> Result<Vec<KdeDevice>, String> {
    let cli = resolve_kdeconnect_cli_with(cli_path).ok_or_else(|| {
        if cli_path.trim().is_empty() {
            "未找到 kdeconnect-cli，请确认已安装 KDE Connect 并至少启动过一次".to_string()
        } else {
            format!("指定的 kdeconnect-cli 路径无效：{}", cli_path.trim())
        }
    })?;
    query_kde_devices(&cli)
}

/// 发送前摘要：返回 (进度卡副文案，例如 `file.png (1.2 MB)`，总字节)
pub fn send_file_summary(files: &[String]) -> Result<(String, u64), String> {
    let mut valid: Vec<(String, u64)> = Vec::new();
    for raw in files {
        let clean = raw.trim().trim_matches('"');
        if clean.is_empty() {
            continue;
        }
        let path = PathBuf::from(clean);
        let meta = fs::metadata(&path).map_err(|_| format!("找不到文件：{clean}"))?;
        if !meta.is_file() {
            return Err("只支持发送单个或多个文件，不支持直接发送文件夹。".to_string());
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(clean)
            .to_string();
        valid.push((name, meta.len()));
    }
    if valid.is_empty() {
        return Err("没有可发送的文件。".to_string());
    }
    let total: u64 = valid.iter().map(|(_, s)| *s).sum();
    let body = if valid.len() == 1 {
        format!("{} ({})", valid[0].0, format_file_size(valid[0].1))
    } else {
        format!("{} 等 {} 个文件（共 {}）", valid[0].0, valid.len(), format_file_size(total))
    };
    Ok((body, total))
}

/// 打开 KDE Connect 桌面应用（零黑框，不弹控制台）
pub fn open_kde_connect() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let names = ["kdeconnect-app.exe", "kdeconnect.exe", "kdeconnect"];
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(paths) = std::env::var_os("PATH") {
            roots.extend(std::env::split_paths(&paths));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            roots.push(local.join("Microsoft").join("WindowsApps"));
            roots.push(local.join("Programs").join("KDE Connect").join("bin"));
            roots.push(local.join("Programs").join("KDE Connect"));
            roots.push(local.join("Programs").join("KDE").join("KDE Connect").join("bin"));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var) {
                let dir = PathBuf::from(dir);
                roots.push(dir.join("KDE Connect").join("bin"));
                roots.push(dir.join("KDE Connect"));
            }
        }
        for root in roots {
            for name in names {
                let candidate = root.join(name);
                if candidate.is_file() || candidate.exists() {
                    let mut cmd = Command::new(&candidate);
                    cmd.stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .creation_flags(CREATE_NO_WINDOW);
                    return cmd
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| format!("启动 KDE Connect 失败：{e}"));
                }
            }
        }
        Err("未找到 KDE Connect 应用，请在开始菜单手动打开一次".to_string())
    }
    #[cfg(not(windows))]
    {
        Err("仅支持 Windows".to_string())
    }
}

/// 右键「发送到手机」快捷方式状态检测：(是否已指向当前 md3-notify.exe --send, 状态文案)
#[cfg(windows)]
pub fn query_sendto_shortcut() -> (bool, String) {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    let Some(dir) = sendto_dir() else {
        return (false, "无法定位 shell:sendto 目录".to_string());
    };
    let Ok(current) = std::env::current_exe() else {
        return (false, "无法获取当前程序路径".to_string());
    };
    let current_norm = normalize_path(current.to_string_lossy().as_ref());
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();
        let mut status = (false, "未检测到右键「发送到手机」快捷方式".to_string());
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("lnk")).unwrap_or(false) {
                    continue;
                }
                let Ok(link): Result<IShellLinkW, _> =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                else {
                    continue;
                };
                let Ok(persist) = link.cast::<IPersistFile>() else { continue };
                let wide_path = wide_os(path.as_os_str());
                if persist.Load(PCWSTR(wide_path.as_ptr()), STGM(STGM_READ.0)).is_err() {
                    continue;
                }
                let mut target_buf = [0u16; 1024];
                let _ = link.GetPath(&mut target_buf, std::ptr::null_mut(), 0);
                let target = utf16z_to_string(&target_buf);
                let mut args_buf = [0u16; 512];
                let _ = link.GetArguments(&mut args_buf);
                let args = utf16z_to_string(&args_buf);
                let target_norm = normalize_path(&target);
                if target_norm == current_norm && args.to_ascii_lowercase().contains("--send") {
                    status = (
                        true,
                        format!("已就绪：{}（指向当前 md3-notify.exe --send）", path.display()),
                    );
                    break;
                } else if target_norm.ends_with("md3-notify.exe")
                    || target.to_ascii_lowercase().contains("send_to_phone.ps1")
                {
                    status = (
                        false,
                        format!("检测到旧快捷方式（{}），请点击「一键创建 / 修复」", path.display()),
                    );
                }
            }
        }
        if should_uninit {
            CoUninitialize();
        }
        status
    }
}

#[cfg(not(windows))]
pub fn query_sendto_shortcut() -> (bool, String) {
    (false, "仅支持 Windows".to_string())
}

#[cfg(windows)]
fn sendto_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("Microsoft").join("Windows").join("SendTo"))
}

#[cfg(windows)]
fn wide_os(s: &OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn utf16z_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

#[cfg(windows)]
fn normalize_path(path: &str) -> String {
    path.trim().trim_matches('"').replace('/', "\\").to_ascii_lowercase()
}

/// 一键创建 / 修复右键「发送到手机」快捷方式（零黑框 md3-notify.exe --send）
#[cfg(windows)]
pub fn create_or_repair_sendto_shortcut() -> Result<String, String> {
    use windows::core::{Interface, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM, STGM_READ,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

    let dir = sendto_dir().ok_or_else(|| "无法定位 shell:sendto 目录".to_string())?;
    fs::create_dir_all(&dir).map_err(|e| format!("创建 SendTo 目录失败：{e}"))?;
    let current = std::env::current_exe().map_err(|e| format!("获取当前程序路径失败：{e}"))?;
    let lnk = dir.join("发送到手机.lnk");
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();
        let result = (|| -> Result<(), String> {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("创建快捷方式 COM 对象失败：{e}"))?;
            let exe_w = wide_os(current.as_os_str());
            link.SetPath(PCWSTR(exe_w.as_ptr()))
                .map_err(|e| format!("设置快捷方式目标失败：{e}"))?;
            let args_w = wide_os(OsStr::new("--send"));
            link.SetArguments(PCWSTR(args_w.as_ptr()))
                .map_err(|e| format!("设置快捷方式参数失败：{e}"))?;
            let desc_w = wide_os(OsStr::new("使用 MD3 Notify 发送到手机"));
            let _ = link.SetDescription(PCWSTR(desc_w.as_ptr()));
            let icon = current
                .parent()
                .map(|p| p.join("app_icon.ico"))
                .filter(|p| p.is_file())
                .unwrap_or_else(|| current.clone());
            let icon_w = wide_os(icon.as_os_str());
            let _ = link.SetIconLocation(PCWSTR(icon_w.as_ptr()), 0);
            let persist = link
                .cast::<IPersistFile>()
                .map_err(|e| format!("保存快捷方式失败：{e}"))?;
            let lnk_w = wide_os(lnk.as_os_str());
            persist
                .Save(PCWSTR(lnk_w.as_ptr()), true)
                .map_err(|e| format!("保存快捷方式文件失败：{e}"))?;
            // 顺带修复 SendTo 中仍指向旧 PowerShell / 旧 md3-notify.exe 路径的快捷方式
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let stale = entry.path();
                    if stale == lnk
                        || !stale.extension().and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("lnk"))
                            .unwrap_or(false)
                    {
                        continue;
                    }
                    let Ok(probe): Result<IShellLinkW, _> =
                        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                    else { continue; };
                    let Ok(probe_persist) = probe.cast::<IPersistFile>() else { continue };
                    let stale_w = wide_os(stale.as_os_str());
                    if probe_persist.Load(PCWSTR(stale_w.as_ptr()), STGM(STGM_READ.0)).is_err() {
                        continue;
                    }
                    let mut tb = [0u16; 1024];
                    let _ = probe.GetPath(&mut tb, std::ptr::null_mut(), 0);
                    let target = utf16z_to_string(&tb).to_ascii_lowercase();
                    let mut ab = [0u16; 512];
                    let _ = probe.GetArguments(&mut ab);
                    let args = utf16z_to_string(&ab).to_ascii_lowercase();
                    let is_stale = target.contains("send_to_phone.ps1")
                        || (target.ends_with("md3-notify.exe") && !args.contains("--send"));
                    if is_stale {
                        let _ = persist.Save(PCWSTR(stale_w.as_ptr()), true);
                    }
                }
            }
            Ok(())
        })();
        if should_uninit {
            CoUninitialize();
        }
        result?;
    }
    Ok(format!("已创建/修复快捷方式：{}", lnk.display()))
}

#[cfg(not(windows))]
pub fn create_or_repair_sendto_shortcut() -> Result<String, String> {
    Err("仅支持 Windows".to_string())
}

fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.2} GB", value / GB)
    } else if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.0} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

/// 发送一个或多个文件到手机；`device_id` 为空时仅在恰好发现 1 台在线设备时自动识别。
#[allow(dead_code)]
pub fn send_files(
    files: &[String],
    device_id: &str,
    device_label: &str,
) -> Result<SendReport, String> {
    send_files_with(files, device_id, device_label, "")
}

pub fn send_files_with(
    files: &[String],
    device_id: &str,
    device_label: &str,
    cli_path: &str,
) -> Result<SendReport, String> {
    let mut valid_files: Vec<(PathBuf, String, u64)> = Vec::new();
    for raw in files {
        let clean = raw.trim().trim_matches('"');
        if clean.is_empty() {
            continue;
        }
        let path = PathBuf::from(clean);
        let Ok(meta) = fs::metadata(&path) else {
            return Err(format!("找不到文件：{clean}"));
        };
        if !meta.is_file() {
            return Err("只支持发送单个或多个文件，不支持直接发送文件夹。".to_string());
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(clean)
            .to_string();
        valid_files.push((path, name, meta.len()));
    }
    if valid_files.is_empty() {
        return Err("没有可发送的文件。".to_string());
    }

    let cli = resolve_kdeconnect_cli_with(cli_path).ok_or_else(|| {
        if cli_path.trim().is_empty() {
            "未检测到 KDE Connect：未找到 kdeconnect-cli，请确认已安装并启动过 KDE Connect。".to_string()
        } else {
            format!("指定的 kdeconnect-cli 路径无效：{}", cli_path.trim())
        }
    })?;
    let discovered: Vec<KdeDevice> = query_kde_devices(&cli)?
        .into_iter()
        .filter(|dev| dev.online)
        .collect();

    let configured_id = device_id.trim();
    let configured_label = device_label.trim();
    let mut auto_device: Option<(String, String)> = None;
    let target: KdeDevice = if !configured_id.is_empty() {
        if let Some(found) = discovered
            .iter()
            .find(|d| d.id.eq_ignore_ascii_case(configured_id))
        {
            KdeDevice {
                id: found.id.clone(),
                online: true,
                name: if configured_label.is_empty() {
                    found.name.clone()
                } else {
                    configured_label.to_string()
                },
            }
        } else if discovered.len() == 1 {
            let only = &discovered[0];
            auto_device = Some((only.id.clone(), only.name.clone()));
            KdeDevice {
                id: only.id.clone(),
                online: true,
                name: if configured_label.is_empty() {
                    only.name.clone()
                } else {
                    configured_label.to_string()
                },
            }
        } else if discovered.is_empty() {
            return Err(format!(
                "{} 当前未在线（没有发现已配对且在线的手机）。",
                if configured_label.is_empty() {
                    configured_id
                } else {
                    configured_label
                }
            ));
        } else {
            return Err(format!(
                "{} 当前未在线，请在设置 → KDE Connect 中选择在线设备。",
                if configured_label.is_empty() {
                    configured_id
                } else {
                    configured_label
                }
            ));
        }
    } else if discovered.len() == 1 {
        let only = &discovered[0];
        auto_device = Some((only.id.clone(), only.name.clone()));
        KdeDevice {
            id: only.id.clone(),
            online: true,
            name: if configured_label.is_empty() {
                only.name.clone()
            } else {
                configured_label.to_string()
            },
        }
    } else if discovered.len() >= 2 {
        return Err("发现多台在线设备，请在设置 → KDE Connect 中选择默认设备 ID。".to_string());
    } else {
        return Err("没有发现已配对且在线的手机，请确认手机与电脑在同一局域网且 KDE Connect 正在运行。".to_string());
    };

    let total_bytes: u64 = valid_files.iter().map(|(_, _, size)| *size).sum();
    let mut failed: Vec<String> = Vec::new();
    for (path, name, _) in &valid_files {
        let args = vec![
            "-d".to_string(),
            target.id.clone(),
            "--share".to_string(),
            path.to_string_lossy().to_string(),
        ];
        match run_kde_cli(&cli, &args) {
            Ok(res) if res.success => {}
            Ok(res) => failed.push(format!("{name}：{}", res.error_text())),
            Err(err) => failed.push(format!("{name}：{err}")),
        }
    }
    if !failed.is_empty() {
        return Err(format!("发送失败：{}", failed.join("；")));
    }

    let title = if valid_files.len() == 1 {
        format!("已提交到 {}", target.name)
    } else {
        format!("已提交 {} 个文件到 {}", valid_files.len(), target.name)
    };
    let body = if valid_files.len() == 1 {
        format!(
            "{}（{}）",
            valid_files[0].1,
            format_file_size(valid_files[0].2)
        )
    } else {
        format!("总大小 {}", format_file_size(total_bytes))
    };
    Ok(SendReport {
        title,
        body,
        auto_device,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kdeconnect_available_output() {
        let raw = "No devices found\r\n- Pixel 8: 0123456789abcdef0123456789abcdef\r\n- My: Phone: fedcba9876543210fedcba9876543210\r\n";
        let devices = parse_devices(raw, false);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].name, "Pixel 8");
        assert_eq!(devices[0].id, "0123456789abcdef0123456789abcdef");
        assert_eq!(devices[1].name, "My: Phone");
    }

    #[test]
    fn parses_chinese_windows_and_generic_ids() {
        let raw = "- 小米手机: a1b2_c3d4-e5f6 (已配对且在线)\r\n- KB2000: 0123456789abcdef0123456789abcdef (离线)\r\n";
        let hints = parse_devices_with_hints(raw);
        assert_eq!(hints.len(), 2);
        assert_eq!(hints[0].0.name, "小米手机");
        assert_eq!(hints[0].0.id, "a1b2_c3d4-e5f6");
        assert_eq!(hints[0].1, Some(true));
        assert_eq!(hints[1].0.name, "KB2000");
        assert_eq!(hints[1].1, Some(false));
    }

    #[test]
    fn formats_file_sizes() {
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2 KB");
        assert_eq!(format_file_size(3 * 1024 * 1024), "3.0 MB");
        assert_eq!(format_file_size(2 * 1024 * 1024 * 1024), "2.00 GB");
    }
}