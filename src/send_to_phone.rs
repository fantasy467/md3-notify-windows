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
pub fn resolve_kdeconnect_cli() -> Option<PathBuf> {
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

/// 解析 `kdeconnect-cli --list-available` / `--list-devices` 输出：
/// 形如 `- Pixel 8: 0123456789abcdef...`（设备名可包含冒号，ID 为末尾 16+ 位十六进制）。
fn parse_devices(stdout: &str, skip_unreachable: bool) -> Vec<KdeDevice> {
    let mut devices: Vec<KdeDevice> = Vec::new();
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if skip_unreachable && line.to_ascii_lowercase().contains("unreachable") {
            continue;
        }
        let clean = line.trim_start_matches('-').trim();
        let Some(colon) = clean.rfind(':') else {
            continue;
        };
        let name = clean[..colon].trim();
        let rest = clean[colon + 1..].trim();
        let id: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        if name.is_empty() || id.len() < 16 {
            continue;
        }
        let tail = rest[id.len()..].trim();
        if !tail.is_empty() && !tail.starts_with('(') {
            continue;
        }
        let id_lower = id.to_ascii_lowercase();
        if !devices.iter().any(|d| d.id.eq_ignore_ascii_case(&id_lower)) {
            devices.push(KdeDevice {
                name: name.to_string(),
                id: id_lower,
            });
        }
    }
    devices
}

/// 供设置窗口 KDE Connect 标签页在后台线程调用：异步懒加载设备列表。
pub fn list_kde_devices() -> Result<Vec<KdeDevice>, String> {
    let cli = resolve_kdeconnect_cli().ok_or_else(|| {
        "未找到 kdeconnect-cli（请安装 KDE Connect，兼容 Store 版 WindowsApps 路径）".to_string()
    })?;
    let available = run_kde_cli(&cli, &["--list-available".to_string()])?;
    if !available.success {
        return Err(format!(
            "kdeconnect-cli --list-available 失败：{}",
            available.error_text()
        ));
    }
    let mut devices = parse_devices(&available.stdout, false);
    if devices.is_empty() {
        if let Ok(paired) = run_kde_cli(&cli, &["--list-devices".to_string()]) {
            if paired.success {
                devices = parse_devices(&paired.stdout, true);
            }
        }
    }
    Ok(devices)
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
pub fn send_files(
    files: &[String],
    device_id: &str,
    device_label: &str,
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

    let cli = resolve_kdeconnect_cli().ok_or_else(|| {
        "未检测到 KDE Connect：未找到 kdeconnect-cli（兼容 Store 版 WindowsApps 路径）。".to_string()
    })?;
    let list = run_kde_cli(&cli, &["--list-available".to_string()])?;
    if !list.success {
        return Err(format!(
            "未检测到 KDE Connect：{}",
            list.error_text()
        ));
    }
    let discovered = parse_devices(&list.stdout, false);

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
    fn formats_file_sizes() {
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2 KB");
        assert_eq!(format_file_size(3 * 1024 * 1024), "3.0 MB");
        assert_eq!(format_file_size(2 * 1024 * 1024 * 1024), "2.00 GB");
    }
}