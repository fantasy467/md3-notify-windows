//! 剪贴板事件监听：隐藏消息窗口 + `AddClipboardFormatListener` / `WM_CLIPBOARDUPDATE`。
//!
//! 完全事件驱动（不是轮询）：窗口线程只负责收消息并投递到 channel，
//! 主线程的 `poll_timer` 每 250ms 消费一次 channel，去重后弹卡片并写入历史。
//! 这里还提供写剪贴板工具 `set_clipboard_text`，供历史窗口「点击复制」复用。

use crate::msg_window::{self, MessageWindowHandle, WindowEvent};

const CLASS_NAME: &str = "Md3NotifyClipboardWatch";

pub struct ClipboardWatchHandle {
    events: MessageWindowHandle,
    /// 连续相同文本去重（只保留上一条有效文本）
    last_text: String,
}

impl ClipboardWatchHandle {
    pub fn start() -> Result<Self, String> {
        let events = msg_window::spawn(CLASS_NAME, true, Vec::new())?;
        Ok(Self {
            events,
            last_text: String::new(),
        })
    }

    /// 非阻塞消费剪贴板更新事件（channel → 过滤空文本 / 连续重复文本）
    pub fn drain(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        while let Ok(ev) = self.events.rx.try_recv() {
            if !matches!(ev, WindowEvent::ClipboardUpdate) {
                continue;
            }
            let Some(raw) = read_clipboard_text() else {
                continue;
            };
            let text = raw.trim_end_matches('\0').to_string();
            if text.trim().is_empty() {
                continue;
            }
            if text == self.last_text {
                continue;
            }
            self.last_text = text.clone();
            out.push(text);
        }
        out
    }
}

/// 当前剪贴板是否等于程序刚刚自己写入的文本（用于抑制自写剪贴板触发的重复记录）
pub fn is_same_text(a: &str, b: &str) -> bool {
    !a.is_empty() && a == b
}

#[cfg(windows)]
pub fn read_clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let text = (|| {
            let handle: HANDLE = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let ptr = GlobalLock(hglobal);
            if ptr.is_null() {
                return None;
            }
            let max_units = GlobalSize(hglobal) / std::mem::size_of::<u16>();
            let base = ptr as *const u16;
            let mut len = 0usize;
            while len < max_units && *base.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(base, len);
            let result = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hglobal);
            Some(result)
        })();
        let _ = CloseClipboard();
        text
    }
}

#[cfg(not(windows))]
pub fn read_clipboard_text() -> Option<String> {
    None
}

#[cfg(windows)]
pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    unsafe {
        OpenClipboard(None).map_err(|e| format!("打开剪贴板失败：{e}"))?;
        let result = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("清空剪贴板失败：{e}"))?;
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = wide.len() * std::mem::size_of::<u16>();
            let hmem =
                GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|e| format!("分配剪贴板内存失败：{e}"))?;
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                return Err("锁定剪贴板内存失败".to_string());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, bytes);
            let _ = GlobalUnlock(hmem);
            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0)))
                .map_err(|e| format!("写入剪贴板失败：{e}"))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

#[cfg(not(windows))]
pub fn set_clipboard_text(_text: &str) -> Result<(), String> {
    Err("剪贴板写入仅在 Windows 上可用".to_string())
}