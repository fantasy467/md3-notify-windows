//! 最小化隐藏消息窗口：在后台线程创建 message-only window 并运行消息循环，
//! 把 `WM_CLIPBOARDUPDATE` / `WM_HOTKEY` 等窗口消息转为 channel 事件，
//! 供主线程的现有 `poll_timer`（250ms）集中处理。

#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub enum WindowEvent {
    /// `WM_CLIPBOARDUPDATE`
    ClipboardUpdate,
    /// `WM_HOTKEY` 携带的热键 id
    Hotkey(i32),
}

pub struct MessageWindowHandle {
    pub rx: Receiver<WindowEvent>,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
    };
    use windows::Win32::System::DataExchange::{
        AddClipboardFormatListener, RemoveClipboardFormatListener,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        PostQuitMessage, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_DESTROY, WM_HOTKEY, WNDCLASSW,
    };

    static HANDLERS: OnceLock<Mutex<HashMap<isize, Sender<WindowEvent>>>> = OnceLock::new();

    fn handlers() -> &'static Mutex<HashMap<isize, Sender<WindowEvent>>> {
        HANDLERS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CLIPBOARDUPDATE => {
                if let Some(tx) = handlers()
                    .lock()
                    .ok()
                    .and_then(|map| map.get(&(hwnd.0 as isize)).cloned())
                {
                    let _ = tx.send(WindowEvent::ClipboardUpdate);
                }
                LRESULT(0)
            }
            WM_HOTKEY => {
                if let Some(tx) = handlers()
                    .lock()
                    .ok()
                    .and_then(|map| map.get(&(hwnd.0 as isize)).cloned())
                {
                    let _ = tx.send(WindowEvent::Hotkey(wparam.0 as i32));
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                if let Ok(mut map) = handlers().lock() {
                    map.remove(&(hwnd.0 as isize));
                }
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        class_name: &'static str,
        listen_clipboard: bool,
        hotkeys: Vec<(i32, u32, u32)>,
    ) -> Result<MessageWindowHandle, String> {
        let (tx, rx) = mpsc::channel::<WindowEvent>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        thread::Builder::new()
            .name(format!("msg-{class_name}"))
            .spawn(move || {
                if let Err(err) = unsafe { run_message_window(class_name, tx, ready_tx.clone(), listen_clipboard, hotkeys) } {
                    let _ = ready_tx.send(Err(err));
                }
            })
            .map_err(|e| format!("创建隐藏消息窗口线程失败：{e}"))?;

        match ready_rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(MessageWindowHandle { rx }),
            Ok(Err(err)) => Err(err),
            Err(_) => Err("隐藏消息窗口初始化超时".to_string()),
        }
    }

    unsafe fn run_message_window(
        class_name: &'static str,
        tx: Sender<WindowEvent>,
        ready_tx: Sender<Result<(), String>>,
        listen_clipboard: bool,
        hotkeys: Vec<(i32, u32, u32)>,
    ) -> Result<(), String> {
        let class_w = wide(class_name);
        let hmodule = unsafe { GetModuleHandleW(PCWSTR::null()) }
            .map_err(|e| format!("GetModuleHandleW 失败：{e}"))?;
        let hinstance = HINSTANCE(hmodule.0);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            lpszMenuName: PCWSTR::null(),
            lpszClassName: PCWSTR(class_w.as_ptr()),
            ..Default::default()
        };
        if unsafe { RegisterClassW(&wc) } == 0 {
            let code = unsafe { GetLastError() };
            // 1410 = ERROR_CLASS_ALREADY_EXISTS（重复初始化时忽略即可）
            if code.0 != 1410 {
                return Err(format!("RegisterClassW 失败：{}", code.0));
            }
        }

        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_w.as_ptr()),
                PWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW 失败：{e}"))?;

        if let Ok(mut map) = handlers().lock() {
            map.insert(hwnd.0 as isize, tx);
        }

        let mut registered_hotkeys: Vec<(i32,) > = Vec::new();
        let mut clipboard_ok = false;
        let setup = (|| -> Result<(), String> {
            if listen_clipboard {
                unsafe { AddClipboardFormatListener(hwnd) }
                    .map_err(|e| format!("AddClipboardFormatListener 失败：{e}"))?;
                clipboard_ok = true;
            }
            for (id, modifiers, vk) in &hotkeys {
                unsafe {
                    RegisterHotKey(
                        Some(hwnd),
                        *id,
                        HOT_KEY_MODIFIERS(*modifiers),
                        *vk,
                    )
                }
                .map_err(|e| format!("RegisterHotKey 失败（id={id}）：{e}"))?;
                registered_hotkeys.push((*id,));
            }
            Ok(())
        })();

        if let Err(err) = setup {
            unsafe {
                for (id,) in &registered_hotkeys {
                    let _ = UnregisterHotKey(Some(hwnd), *id);
                }
                if clipboard_ok {
                    let _ = RemoveClipboardFormatListener(hwnd);
                }
                let _ = DestroyWindow(hwnd);
            }
            return Err(err);
        }

        let _ = ready_tx.send(Ok(()));
        drop(ready_tx);

        let mut msg = MSG::default();
        loop {
            let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            if ret.0 <= 0 {
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn spawn(
        _class_name: &'static str,
        _listen_clipboard: bool,
        _hotkeys: Vec<(i32, u32, u32)>,
    ) -> Result<MessageWindowHandle, String> {
        let (_tx, rx) = mpsc::channel();
        Ok(MessageWindowHandle { rx })
    }
}

pub use imp::spawn;