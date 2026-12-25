//! Syncthing 轻量化托管（替代 SyncTrayzor 外壳）：
//! 不重写 Syncthing 协议，只负责在后台静默拉起 / 关闭用户本地现有的 `syncthing.exe`。
//!
//! - 启动参数固定为 `--no-browser --no-console`，Windows 下附带 `CREATE_NO_WINDOW` 避免黑框闪烁；
//! - 不指定 `--home`，直接沿用用户原有 Syncthing 配置目录（`%LOCALAPPDATA%\Syncthing` 等）与设备配对；
//! - 退出时优先通过本地 REST API（`/rest/system/shutdown`，读取 `config.xml` 中的 `<apikey>`）
//!   优雅关闭由本程序拉起的子进程，超时再强制结束。

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct SyncthingManager {
    base_dir: PathBuf,
    exe_path_setting: String,
    home_dir_setting: String,
    web_url: String,
    api_key_override: String,
    child: Option<Child>,
}

impl SyncthingManager {
    pub fn new(base_dir: PathBuf, exe_path_setting: String, web_url: String) -> Self {
        let web_url = if web_url.trim().is_empty() {
            "http://127.0.0.1:8384".to_string()
        } else {
            web_url.trim().to_string()
        };
        Self {
            base_dir,
            exe_path_setting,
            home_dir_setting: String::new(),
            web_url,
            api_key_override: String::new(),
            child: None,
        }
    }

    pub fn web_url(&self) -> &str {
        &self.web_url
    }

    /// 设置窗口「应用」后更新可执行文件 / `--home` 目录 / Web 地址 / API Key（不打断已拉起的子进程）
    pub fn set_options(
        &mut self,
        exe_path_setting: String,
        home_dir_setting: String,
        web_url: String,
        api_key_override: String,
    ) {
        self.exe_path_setting = exe_path_setting;
        self.home_dir_setting = home_dir_setting.trim().to_string();
        self.api_key_override = api_key_override.trim().to_string();
        let trimmed = web_url.trim();
        self.web_url = if trimmed.is_empty() {
            "http://127.0.0.1:8384".to_string()
        } else {
            trimmed.to_string()
        };
    }

    fn refresh(&mut self) {
        let exited = match self.child.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(Some(_)) => true,
                Ok(None) => false,
                Err(_) => true,
            },
            None => false,
        };
        if exited {
            self.child = None;
        }
    }

    pub fn is_running(&mut self) -> bool {
        self.refresh();
        self.child.is_some()
    }

    /// 启动 / 停止切换；返回切换后的运行状态（true=已启动，false=已停止）
    pub fn toggle(&mut self) -> Result<bool, String> {
        if self.is_running() {
            self.stop();
            Ok(false)
        } else {
            self.start()?;
            Ok(true)
        }
    }

    /// 查找本地现有的 `syncthing.exe`：
    /// 配置项 `SyncthingExePath` → 程序目录 → `PATH` → 常见安装位置。
    pub fn resolve_exe(&self) -> Option<PathBuf> {
        let configured = self.exe_path_setting.trim();
        if !configured.is_empty() {
            let direct = PathBuf::from(configured);
            if direct.is_file() {
                return Some(direct);
            }
            let relative = self.base_dir.join(configured);
            if relative.is_file() {
                return Some(relative);
            }
        }

        let local = self.base_dir.join("syncthing.exe");
        if local.is_file() {
            return Some(local);
        }

        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                let candidate = dir.join("syncthing.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }

        let mut common_dirs: Vec<PathBuf> = Vec::new();
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
            let root = PathBuf::from(local_appdata);
            common_dirs.push(root.join("Syncthing"));
            // SyncTrayzor 常见位置（当前用户安装、内置 syncthing）
            common_dirs.push(root.join("Programs").join("SyncTrayzor"));
            common_dirs.push(root.join("Programs").join("SyncTrayzor").join("resources"));
            common_dirs.push(root.join("Programs").join("Syncthing"));
            common_dirs.push(root.join("SyncTrayzor"));
            common_dirs.push(root.join("Microsoft").join("WinGet").join("Links"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let root = PathBuf::from(appdata);
            common_dirs.push(root.join("SyncTrayzor"));
            common_dirs.push(root.join("SyncTrayzor").join("bin"));
            common_dirs.push(root.join("SyncTrayzor").join("syncthing"));
            common_dirs.push(root.join("Syncthing"));
        }
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            let root = PathBuf::from(program_files);
            common_dirs.push(root.join("Syncthing"));
            common_dirs.push(root.join("SyncTrayzor"));
        }
        if let Some(program_files_x86) = std::env::var_os("ProgramFiles(x86)") {
            let root = PathBuf::from(program_files_x86);
            common_dirs.push(root.join("Syncthing"));
            common_dirs.push(root.join("SyncTrayzor"));
        }
        common_dirs
            .into_iter()
            .map(|dir| dir.join("syncthing.exe"))
            .find(|candidate| candidate.is_file())
    }

    pub fn start(&mut self) -> Result<(), String> {
        self.refresh();
        if self.child.is_some() {
            return Ok(());
        }
        let exe = self.resolve_exe().ok_or_else(|| {
            let configured = self.exe_path_setting.trim();
            if configured.is_empty() {
                "未找到 syncthing.exe：已查找程序目录、PATH 与 SyncTrayzor / Syncthing 常见安装位置。请在设置「应用与跳转」中指定 SyncthingExePath。".to_string()
            } else {
                format!(
                    "未找到 syncthing.exe：SyncthingExePath 指向的「{configured}」不存在；已查找程序目录、PATH 与 SyncTrayzor / Syncthing 常见安装位置。请在设置「应用与跳转」中修正 SyncthingExePath。"
                )
            }
        })?;

        let mut cmd = Command::new(&exe);
        cmd.args(["--no-browser", "--no-console"]);
        // 沿用用户原有 Syncthing 配置目录与设备配对：
        // 默认目录（%LOCALAPPDATA%\Syncthing）存在配置时直接沿用；
        // 若配置在 SyncTrayzor / 程序目录等非默认位置，则显式 --home 指向该目录。
        let configured_home = self.home_dir_setting.trim();
        if !configured_home.is_empty() {
            // 用户显式指定 --home：严格沿用该目录（只读配置 / 读写 Syncthing 自身配置，绝不清理目录）
            cmd.arg(format!("--home={}", configured_home));
        } else if let Some(home_dir) = self.detect_existing_home_dir() {
            cmd.arg(format!("--home={}", home_dir.display()));
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(windows))]
        let _ = CREATE_NO_WINDOW;

        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "启动 syncthing.exe 失败（{}）：{e}。请检查 SyncthingExePath 是否指向可执行文件",
                exe.display()
            )
        })?;

        // 短时间内立即退出通常意味着端口被占用 / 配置错误，回报给用户
        std::thread::sleep(Duration::from_millis(350));
        match child.try_wait() {
            Ok(Some(status)) => {
                let code = status.code().map(|c| c.to_string()).unwrap_or_else(|| "未知".to_string());
                return Err(format!(
                    "syncthing.exe 启动后立即退出（退出码 {code}）：可能是端口被占用或配置目录错误，请检查 Syncthing 日志与 SyncthingExePath"
                ));
            }
            _ => {}
        }

        self.child = Some(child);
        Ok(())
    }

    /// 打开 Web 控制台前调用：若当前没有由本程序拉起的进程且 Web 端口未监听，
    /// 先静默拉起 local syncthing.exe；启动失败/端口未就绪时返回明确错误，避免浏览器只显示 ERR_CONNECTION_REFUSED。
    pub fn ensure_running_for_console(&mut self) -> Result<(), String> {
        self.refresh();
        let running_here = self.child.is_some();
        if !running_here && !is_web_reachable(&self.web_url) {
            self.start()?;
        }
        if wait_for_web(&self.web_url, 2500) {
            return Ok(());
        }
        if self.child.is_some() {
            Err(format!(
                "syncthing.exe 已启动，但 Web 控制台 {} 无响应；请检查 SyncthingWebUrl 或 Syncthing 配置目录",
                self.web_url
            ))
        } else {
            Err(format!(
                "Syncthing 未运行，且 Web 控制台 {} 无法连接；请检查 SyncthingWebUrl 或先启动 Syncthing",
                self.web_url
            ))
        }
    }

    /// 关闭由本程序拉起的 `syncthing.exe`：优先 REST API 优雅退出，超时再强制结束。
    pub fn stop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }

        if let Some(api_key) = self.find_api_key() {
            if request_graceful_shutdown(&self.web_url, &api_key) {
                for _ in 0..20 {
                    if matches!(child.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }

        let _ = child.kill();
        let _ = child.wait();
    }

    pub fn shutdown(&mut self) {
        self.stop();
    }

    /// 外部已通过 REST `/rest/system/shutdown` 优雅关闭后调用：只做不阻塞的收尾，
    /// 若子进程仍在（未在超时内退出）再强制结束，避免在 UI 线程重复 HTTP 等待。
    pub fn reap_or_kill_owned(&mut self) {
        self.refresh();
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// 探测用户已有的 Syncthing 配置目录：若默认 `%LOCALAPPDATA%\Syncthing` 有 config.xml，
/// 返回 None（不传 `--home`，沿用默认）；否则在 SyncTrayzor / 程序目录等候选位置中查找。
    fn detect_existing_home_dir(&self) -> Option<PathBuf> {
        let default_dir = std::env::var_os("LOCALAPPDATA")
            .map(|dir| PathBuf::from(dir).join("Syncthing"));
        if let Some(default_dir) = &default_dir {
            if default_dir.join("config.xml").is_file() {
                return None;
            }
        }

        let mut dirs = vec![self.base_dir.clone()];
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let root = PathBuf::from(appdata);
            dirs.push(root.join("SyncTrayzor").join("syncthing-config"));
            dirs.push(root.join("SyncTrayzor").join("config"));
            dirs.push(root.join("SyncTrayzor"));
            dirs.push(root.join("Syncthing"));
        }
        dirs.into_iter()
            .filter(|dir| default_dir.as_ref() != Some(dir))
            .find(|dir| dir.join("config.xml").is_file())
    }

    /// 读取用户原有 Syncthing `config.xml` 中的 `<apikey>`（只读，不修改配置）；手动填写优先。
    fn find_api_key(&self) -> Option<String> {
        if !self.api_key_override.trim().is_empty() {
            return Some(self.api_key_override.trim().to_string());
        }
        for path in self.config_xml_candidates() {
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(key) = extract_api_key(&raw) {
                return Some(key);
            }
        }
        None
    }

    fn config_xml_candidates(&self) -> Vec<PathBuf> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        let configured_home = self.home_dir_setting.trim();
        if !configured_home.is_empty() {
            let p = PathBuf::from(configured_home);
            if p.is_file() {
                candidates.push(p);
            } else {
                candidates.push(p.join("config.xml"));
            }
        }
        candidates.push(self.base_dir.join("config.xml"));
        if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local_appdata).join("Syncthing").join("config.xml"));
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let root = PathBuf::from(appdata);
            candidates.push(root.join("Syncthing").join("config.xml"));
            candidates.push(root.join("SyncTrayzor").join("config").join("config.xml"));
            candidates.push(root.join("SyncTrayzor").join("syncthing-config").join("config.xml"));
            candidates.push(root.join("SyncTrayzor").join("config.xml"));
        }
        candidates
    }
}

fn extract_api_key(xml: &str) -> Option<String> {
    let start_tag = "<apikey>";
    let end_tag = "</apikey>";
    let start = xml.find(start_tag)? + start_tag.len();
    let end = xml[start..].find(end_tag)? + start;
    let key = xml[start..end].trim();
    if key.is_empty() {
        None
    } else {
        Some(key.to_string())
    }
}

/// 调用 Syncthing 本地 REST API 的 `/rest/system/shutdown`（纯 TCP HTTP/1.1，无需额外依赖）。
fn request_graceful_shutdown(web_url: &str, api_key: &str) -> bool {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};

    let Some(rest) = web_url.strip_prefix("http://") else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("").trim();
    if host_port.is_empty() || api_key.is_empty() {
        return false;
    }
    let Ok(mut addrs) = host_port.to_socket_addrs() else {
        return false;
    };
    let Some(addr) = addrs.next() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));

    let request = format!(
        "POST /rest/system/shutdown HTTP/1.1\r\nHost: {host_port}\r\nX-API-Key: {api_key}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut response = [0u8; 64];
    let Ok(n) = stream.read(&mut response) else {
        return false;
    };
    let head = String::from_utf8_lossy(&response[..n]);
    head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")
}

fn host_port_of(web_url: &str) -> Option<&str> {
    let rest = web_url
        .strip_prefix("http://")
        .or_else(|| web_url.strip_prefix("https://"))?;
    let host_port = rest.split('/').next().unwrap_or("").trim();
    if host_port.is_empty() {
        None
    } else {
        Some(host_port)
    }
}

fn is_web_reachable(web_url: &str) -> bool {
    use std::net::{TcpStream, ToSocketAddrs};
    let Some(host_port) = host_port_of(web_url) else {
        return false;
    };
    let Ok(addrs) = host_port.to_socket_addrs() else {
        return false;
    };
    for addr in addrs {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok() {
            return true;
        }
    }
    false
}

fn wait_for_web(web_url: &str, timeout_ms: u64) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if is_web_reachable(web_url) {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn open_web_console(web_url: &str) -> Result<(), String> {
    crate::sunshine::open_url(web_url)
}

#[allow(dead_code)]
pub fn default_web_url() -> &'static str {
    "http://127.0.0.1:8384"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn parses_api_key() {
        let xml = "<config><gui>\n  <apikey>abc123XYZ</apikey>\n</gui></config>";
        assert_eq!(extract_api_key(xml).as_deref(), Some("abc123XYZ"));
    }

    #[test]
    fn missing_api_key() {
        assert_eq!(extract_api_key("<config></config>"), None);
    }

    #[test]
    fn config_candidates_include_base_dir() {
        let mgr = SyncthingManager::new(
            PathBuf::from("/tmp/base"),
            String::new(),
            String::new(),
        );
        assert_eq!(mgr.web_url(), "http://127.0.0.1:8384");
        assert!(mgr.config_xml_candidates().contains(&Path::new("/tmp/base/config.xml").to_path_buf()));
    }
}