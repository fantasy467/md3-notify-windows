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

/// Sunshine 服务当前状态（仅用于托盘菜单文字显示与禁用状态探测）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    Stopped,
    Paused,
    Pending,
    NotFound,
    Unknown,
}

impl ServiceState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "运行中",
            Self::Stopped => "已停止",
            Self::Paused => "已暂停",
            Self::Pending => "切换中",
            Self::NotFound => "未安装",
            Self::Unknown => "未知",
        }
    }
}

/// 只读探测 `SunshineService` 状态：仅需 `SC_MANAGER_CONNECT` + `SERVICE_QUERY_STATUS`，
/// 普通用户权限即可，不触发 UAC。
pub fn query_service_state() -> ServiceState {
    #[cfg(windows)]
    {
        windows_impl::query_service_state()
    }
    #[cfg(not(windows))]
    {
        ServiceState::Unknown
    }
}

/// 用系统默认浏览器打开 Sunshine 本地 Web 控制台（`https://localhost:47990`）。
pub fn open_console() -> Result<(), String> {
    open_url(SUNSHINE_CONSOLE_URL)
}

/// 用系统默认浏览器打开任意 URL（Syncthing 控制台等也复用这里）。
pub fn open_url(url: &str) -> Result<(), String> {
    shell_execute("open", url, "", false)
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

#[cfg(windows)]
mod windows_impl {
    use super::{ServiceState, SUNSHINE_SERVICE_NAME};
    use windows::core::{PCWSTR, HSTRING};
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatusEx,
        SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO, SERVICE_CONTINUE_PENDING, SERVICE_PAUSED,
        SERVICE_PAUSE_PENDING, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START_PENDING,
        SERVICE_STATUS_PROCESS, SERVICE_STOPPED, SERVICE_STOP_PENDING,
    };

    pub fn query_service_state() -> ServiceState {
        unsafe {
            let Ok(scm) =
                OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
            else {
                return ServiceState::Unknown;
            };
            let service = OpenServiceW(
                scm,
                &HSTRING::from(SUNSHINE_SERVICE_NAME),
                SERVICE_QUERY_STATUS,
            );
            let _ = CloseServiceHandle(scm);
            let service = match service {
                Ok(handle) => handle,
                Err(err) => {
                    // 0x80070424 = HRESULT_FROM_WIN32(ERROR_SERVICE_DOES_NOT_EXIST)
                    return if err.code().0 as u32 == 0x8007_0424 {
                        ServiceState::NotFound
                    } else {
                        ServiceState::Unknown
                    };
                }
            };

            let mut status: SERVICE_STATUS_PROCESS = std::mem::zeroed();
            let mut needed = 0u32;
            let buffer = std::slice::from_raw_parts_mut(
                &mut status as *mut SERVICE_STATUS_PROCESS as *mut u8,
                std::mem::size_of::<SERVICE_STATUS_PROCESS>(),
            );
            let result = QueryServiceStatusEx(
                service,
                SC_STATUS_PROCESS_INFO,
                Some(buffer),
                &mut needed,
            );
            let _ = CloseServiceHandle(service);
            if result.is_err() {
                return ServiceState::Unknown;
            }

            match status.dwCurrentState {
                SERVICE_RUNNING => ServiceState::Running,
                SERVICE_STOPPED => ServiceState::Stopped,
                SERVICE_PAUSED => ServiceState::Paused,
                SERVICE_START_PENDING | SERVICE_STOP_PENDING | SERVICE_CONTINUE_PENDING
                | SERVICE_PAUSE_PENDING => ServiceState::Pending,
                _ => ServiceState::Unknown,
            }
        }
    }
}