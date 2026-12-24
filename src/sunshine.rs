//! 轻量 Sunshine 托盘入口：不内置 Sunshine 本体，只负责打开本地 Web 控制台，
//! 以及按需提权控制 Windows 服务 `SunshineService`。
//!
//! 主程序始终以普通用户权限常驻；只有用户点击「启动 / 停止 / 重启 Sunshine 服务」时，
//! 才通过 ShellExecuteW 的 `runas` 谓词弹出一次 UAC，由系统临时提权执行 PowerShell 服务命令。

pub const SUNSHINE_CONSOLE_URL: &str = "https://localhost:47990";
pub const SUNSHINE_SERVICE_NAME: &str = "SunshineService";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
}

impl ServiceAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "启动",
            Self::Stop => "停止",
            Self::Restart => "重启",
        }
    }

    fn powershell_script(self) -> String {
        match self {
            Self::Start => {
                format!("Start-Service -Name '{SUNSHINE_SERVICE_NAME}' -ErrorAction Stop")
            }
            Self::Stop => {
                format!("Stop-Service -Name '{SUNSHINE_SERVICE_NAME}' -Force -ErrorAction Stop")
            }
            Self::Restart => {
                format!("Restart-Service -Name '{SUNSHINE_SERVICE_NAME}' -Force -ErrorAction Stop")
            }
        }
    }
}

/// 用系统默认浏览器打开 Sunshine 本地 Web 控制台（`https://localhost:47990`）。
pub fn open_console() -> Result<(), String> {
    shell_execute("open", SUNSHINE_CONSOLE_URL, "", false)
}

/// 按需提权执行 `SunshineService` 的启动 / 停止 / 重启。
/// 仅在本次调用弹出 UAC，主程序本身不申请、不常驻管理员权限。
pub fn control_service(action: ServiceAction) -> Result<(), String> {
    let script = action.powershell_script();
    let params = format!("-NoProfile -NonInteractive -WindowStyle Hidden -Command \"{script}\"");
    shell_execute("runas", "powershell.exe", &params, true)
}

#[cfg(windows)]
fn shell_execute(verb: &str, file: &str, params: &str, hidden: bool) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

    let verb_w = HSTRING::from(verb);
    let file_w = HSTRING::from(file);
    let params_w = HSTRING::from(params);
    let dir_w = HSTRING::from("");
    let show = if hidden { SW_HIDE } else { SW_SHOWNORMAL };
    let result = unsafe { ShellExecuteW(None, &verb_w, &file_w, &params_w, &dir_w, show) };
    let code = result.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW 返回错误码 {code}"))
    }
}

#[cfg(not(windows))]
fn shell_execute(_verb: &str, _file: &str, _params: &str, _hidden: bool) -> Result<(), String> {
    Err("Sunshine 控制仅在 Windows 上可用".to_string())
}