//! Startup environment diagnostics: Per-Monitor DPI v2 awareness + renderer backend.
//!
//! Writes `startup_env.log` next to md3_config.json so release builds (GUI subsystem,
//! no console) can be audited for DPI awareness and the actually selected Slint backend.

use std::path::Path;

#[derive(Debug, Clone)]
pub struct DpiInit {
    pub call_ok: bool,
    pub call_error: String,
    pub awareness_after: String,
    pub context_is_v2: bool,
    pub system_dpi_after: u32,
}

#[cfg(windows)]
fn awareness_name(value: windows::Win32::UI::HiDpi::DPI_AWARENESS) -> &'static str {
    use windows::Win32::UI::HiDpi::DPI_AWARENESS;
    if value == DPI_AWARENESS(2) {
        "PER_MONITOR_AWARE"
    } else if value == DPI_AWARENESS(1) {
        "SYSTEM_AWARE"
    } else if value == DPI_AWARENESS(0) {
        "UNAWARE"
    } else {
        "UNKNOWN"
    }
}

/// Must run before creating any window (including Slint windows).
/// Double-insured by app.manifest `<dpiAwareness>PerMonitorV2</dpiAwareness>`.
pub fn init_dpi_awareness() -> DpiInit {
    #[cfg(windows)]
    {
        use windows::Win32::UI::HiDpi::{
            AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            GetAwarenessFromDpiAwarenessContext, GetDpiForSystem, GetThreadDpiAwarenessContext,
            SetProcessDpiAwarenessContext,
        };
        let call =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let (call_ok, call_error) = match call {
            Ok(()) => (true, String::new()),
            Err(err) => {
                // ERROR_ACCESS_DENIED normally means the manifest already applied the context.
                (false, format!("{err}"))
            }
        };
        let (awareness_after, context_is_v2) = unsafe {
            let ctx = GetThreadDpiAwarenessContext();
            (
                awareness_name(GetAwarenessFromDpiAwarenessContext(ctx)).to_string(),
                AreDpiAwarenessContextsEqual(ctx, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
                    .as_bool(),
            )
        };
        let system_dpi_after = unsafe { GetDpiForSystem() };
        DpiInit {
            call_ok,
            call_error,
            awareness_after,
            context_is_v2,
            system_dpi_after,
        }
    }
    #[cfg(not(windows))]
    {
        DpiInit {
            call_ok: false,
            call_error: "non-windows".to_string(),
            awareness_after: "N/A".to_string(),
            context_is_v2: false,
            system_dpi_after: 0,
        }
    }
}

pub fn write_startup_env_log(
    base_dir: &Path,
    dpi: &DpiInit,
    backend_select_ok: bool,
    backend_error: &str,
    renderer: &str,
) {
    let line = format!(
        "[RuntimeEnv] dpi_call_ok={} dpi_call_error=\"{}\" dpi_awareness=\"{}\" dpi_context_is_v2={} system_dpi={} manifest_dpi=\"PerMonitorV2\" renderer=\"{}\" backend_select_ok={} backend_error=\"{}\"",
        dpi.call_ok,
        dpi.call_error.replace('"', "\\\""),
        dpi.awareness_after,
        dpi.context_is_v2,
        dpi.system_dpi_after,
        renderer.replace('"', "\\\""),
        backend_select_ok,
        backend_error.replace('"', "\\\""),
    );
    println!("{line}");
    let _ = std::fs::write(base_dir.join("startup_env.log"), format!("{line}\n"));
}

/// Append/update the observed Slint scale factor for a created window (settings window).
pub fn log_window_scale(base_dir: &Path, window: &str, scale: f32) {
    let path = base_dir.join("startup_env.log");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let line = format!(
        "[WindowScale] window=\"{}\" scale_factor={:.4} effective_dpi={:.1}\n",
        window,
        scale,
        scale * 96.0
    );
    let mut filtered: String = old
        .lines()
        .filter(|l| !l.starts_with(&format!("[WindowScale] window=\"{}\"", window)))
        .map(|l| format!("{l}\n"))
        .collect();
    filtered.push_str(&line);
    let _ = std::fs::write(path, filtered);
}

/// Log the current process working set (used to audit the 10–35 MB idle-memory target).
pub fn log_memory(base_dir: &Path, tag: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;
        let mut pmc = PROCESS_MEMORY_COUNTERS::default();
        let ok = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut pmc,
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            )
            .is_ok()
        };
        if !ok {
            return;
        }
        let path = base_dir.join("startup_env.log");
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let line = format!(
            "[Memory] tag=\"{}\" working_set_mb={:.2} peak_working_set_mb={:.2}\n",
            tag,
            pmc.WorkingSetSize as f64 / (1024.0 * 1024.0),
            pmc.PeakWorkingSetSize as f64 / (1024.0 * 1024.0),
        );
        let mut filtered: String = old
            .lines()
            .filter(|l| !l.starts_with(&format!("[Memory] tag=\"{}\"", tag)))
            .map(|l| format!("{l}\n"))
            .collect();
        filtered.push_str(&line);
        let _ = std::fs::write(path, filtered);
    }
    #[cfg(not(windows))]
    let _ = (base_dir, tag);
}
