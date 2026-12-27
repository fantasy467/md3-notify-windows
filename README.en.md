# MD3 Notify 2.1

English | [简体中文](README.md)

**A Windows Material Design 3 notification, clipboard, phone-mirroring and cross-device productivity tool — completely rewritten in native Rust, following a unified MD3E theme standard with Cloud Blue default and 13 soft-light presets.**

MD3 Notify 2.0 replaces the PowerShell 5.1 + WPF implementation with a ground-up **Rust + Slint 1.19.1 + windows-rs** rewrite. It ships as a single native executable with no WebView2, Tauri, Electron or Qt runtime, starts quickly and targets 10–35 MB resident memory while calling Windows APIs directly.

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)](#requirements)
[![Rust](https://img.shields.io/badge/Rust-native-000000?logo=rust&logoColor=white)](#why-a-native-rust-rewrite)
[![Slint](https://img.shields.io/badge/UI-Slint%201.19.1-2379F4)](#why-a-native-rust-rewrite)
[![Material Design 3](https://img.shields.io/badge/Material-Design%203-6750A4)](#md3e-ui-and-toast-cards)
[![License](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/fantasy467/md3-notify-windows?label=release)](https://github.com/fantasy467/md3-notify-windows/releases)

> Pair with the [Shizuku Edition of KDE Connect for Android](https://github.com/fantasy467/kdeconnect-android-shizuku) for background clipboard sync on Android 10+; the desktop side uses the [official KDE Connect for Windows](https://github.com/KDE/kdeconnect-kde).

## Download and install

Download the latest installer from [Releases](https://github.com/fantasy467/md3-notify-windows/releases). Starting with 2.0, every public release publishes two Inno Setup `.exe` installers:

| Edition | Installer | Description |
| --- | --- | --- |
| Full | `MD3Notify-Rust-Full-Setup-v2.5.0.exe` | Bundles the latest official scrcpy win64 portable build and Syncthing windows-amd64; ready out of the box |
| Slim | `MD3Notify-Rust-Slim-Setup-v2.5.0.exe` | No bundled third-party binaries; automatically finds local scrcpy / Syncthing or uses custom paths from Settings |

- Installs to `%LOCALAPPDATA%\MD3Notify` by default, no administrator rights required, Simplified Chinese setup wizard.
- Both editions share the same AppId and install directory, so they upgrade and switch in place. Installing Slim over Full automatically removes the bundled `scrcpy\` folder and `syncthing.exe`.
- The installer terminates running `md3-notify.exe`, `scrcpy.exe`, `adb.exe` and `syncthing.exe` before overwriting files, and keeps existing `md3_config.json` / `notify_history.json` data.
- Creates Start Menu and Explorer **Send to → 发送到手机 (Send to phone)** shortcuts automatically.
- Releases include `SHA256SUMS.txt`; third-party licenses are installed under `scrcpy\LICENSE.txt` and `licenses\Syncthing-LICENSE.txt` in the Full edition.

### Upgrading from 1.x (PowerShell version)

- 1.x was built on PowerShell + WPF; 2.0 is a separate native Rust application. **Exit and uninstall the old 1.x version before installing 2.0** so two tray processes do not run at once.
- Configuration and history stay compatible: `md3_config.json` uses `#[serde(default)]` and preserves unknown keys including `_说明_*` comments; `notify_history.json` keeps the same record layout.
- Old `.ps1`, `.vbs` and bundled font files are no longer needed. 2.0 ships only the native `md3-notify.exe`, icons, sound and docs (plus scrcpy / Syncthing in the Full edition).

### Requirements

- Windows 10 1809+ / Windows 11 (x64)
- KDE Connect (`kdeconnect-cli`) for Send to phone
- Full edition already bundles scrcpy and Syncthing; Slim edition works without them for notifications, clipboard, history and shutdown timer

## Why a native Rust rewrite

2.0 is a complete rewrite, not a patch on the old PowerShell script:

- **No managed or web runtime**: no PowerShell startup cost, WPF stack, WebView2, Electron, Tauri or Qt. The release contains one native `md3-notify.exe` (about 14 MB) plus icons and audio assets.
- **Event driven**: clipboard updates use a hidden message window + `AddClipboardFormatListener` receiving `WM_CLIPBOARDUPDATE`; system notifications use WinRT `UserNotificationListener` on a background thread; folder monitoring uses `ReadDirectoryChangesW`; the global hotkey uses `RegisterHotKey` — no busy polling.
- **On-demand native windows**: Settings, History, Clipboard Editor and Shutdown Pill are native Slint windows with zero startup pre-warm. Settings/History/Editor are destroyed on close and release working set; once all toast cards are dismissed `SetProcessWorkingSetSize(-1, -1)` trims cold memory.
- **Direct Windows integration**: topmost no-activate overlays with `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, hidden owner window + `ITaskbarList::DeleteTab` (never shown in taskbar or Alt+Tab), DWM rounded corners, WinRT, COM and DirectWrite via `windows-rs`; all background process launches use `CREATE_NO_WINDOW` so no console windows flash.
- **Native MD3E design system**: colors, shapes, spacing, type scale, state layers, elevation and motion curves live in `ui/theme/tokens.slint`; Slint native `animate` handles enter/exit transitions, tab indicator, switches and copy confirmation, while one transparent top-level `ToastStackWindow` hosts all toasts without per-frame `SetWindowPos` calls.
- **Theme and fonts**: follows Windows light/dark mode; optional system UI font following (noMeiryoUI compatible) parses the full `LOGFONTW` family and weight via DirectWrite GDI Interop.
- **Maintainable single binary**: separate Rust modules (`clipboard_watch`, `notif_watch`, `folder_watch`, `scrcpy`, `send_to_phone`, `syncthing`, `sunshine`, `shutdown`, `system_font`) and reusable Slint components under `ui/components/`; detailed development notes are in [README.rust.md](README.rust.md).

## Features

### MD3E UI and toast cards

- **Frameless pure-white cards**: `#FFFFFF` in Light mode and `#211F26` in Dark mode, no outer border or dividers, only a light single-layer shadow; card width baseline `360px`, height auto-expands for title and up to two lines of body text.
- **Single-window toast stack**: every active card lives in one transparent frameless top-level window, stacked vertically with `8px` gaps. Enter (`opacity + y`), exit (`opacity + x`) and shifting animations run natively inside Slint — no per-frame window moves.
- **Hover behavior**: hovering the card area pauses auto-dismiss countdowns, animates shadow to the hover elevation and fades in the top-right `×`; leaving resumes countdowns.
- **In-place state replacement**: cards with a `replace_key` (scrcpy shown/hidden, send progress → success/error) cross-fade content and reset the timer instead of piling up duplicates.
- **Click actions**: `folder` cards reveal the file with `explorer.exe /select` (or open its parent if moved); `clip` cards write the full text back to the clipboard without re-triggering a toast; `notif` cards focus the source app or an existing mirroring window; `×` only closes the card.
- **Never in taskbar / Alt+Tab**: toasts and the shutdown pill bind to an invisible owner window, set `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, call `ITaskbarList::DeleteTab` and show with `SW_SHOWNOACTIVATE`, so they never steal focus.
- **Edge-aware placement**: reads the target monitor's `rcWork` work area and clamps/scales by DPI before showing, so multi-monitor, negative coordinates and taskbar edges never clip cards.
- **Notification sounds**: bundles `pixel_warm_soft.wav`; independent toggles for other notifications and clipboard, custom `.wav` or system default sound, and tray mute.
- **Automatic light/dark theme**: reads Windows `AppsUseLightTheme` and refreshes periodically.

### Notification sources and history

- **Clipboard watcher**: event-driven clipboard updates, ignores empty text and consecutive duplicates, shows cards and records history with `kind="clip"`; can be paused.
- **WinRT notifications**: background `UserNotificationListener` receives new Windows notifications and filters `WatchedApps` case-insensitively against both `DisplayName` and `AppUserModelId` (KDE Connect / Telegram / AyuGram / SyncTrayzor built in). Permission or runtime failures surface once as a toast and log entry instead of failing silently.
- **Folder watcher**: monitors folders (optionally recursive) for new files, filters `.tmp` / `.crdownload` / `.part` / `.syncthing.*` / `~$*`, recognizes temporary `media.ext.random` files such as `foo.png.RSqJxM` from PixPin and re-checks after 250 ms before notifying — preventing duplicate toasts for one screenshot.
- **Pause / mute controls**: tray **通知 (Notifications)** submenu toggles Pause clipboard notifications, Pause other notifications, and Mute sounds immediately and persists them to config.
- **Notification history window**: created on demand and destroyed on close; full-width clickable search box with `Esc` / blank-click blur; strict 3-column rows (fixed icon, stretchy text column, right-aligned Copy icon button); shows type/source/time/summary, clicking a clipboard/notification row copies full text, clicking a folder row reveals the file, remembers position and size clamped to the work area.
- **Clipboard editor**: opens from clipboard cards or history rows; a hidden window instance is pre-created after startup so it appears instantly and is forced to the foreground; supports multi-line editing, `Ctrl+Enter` save & copy, `Esc` cancel, Cancel / Save & Copy buttons, **Save as TXT** via native dialog, and remembers window size.
- **History limit**: `HistoryMaxItems`, default `50`, editable in Settings.

### scrcpy phone mirroring

- **True multi-device mirroring**: keeps a per-serial map of managed `scrcpy.exe` processes. Launching a second device never kills the first; clicking an already-running device restores and focuses its window; exiting MD3 Notify cleans up every managed child process.
- **Mirror specific device**: tray submenu asynchronously runs `adb devices -l` in the background and lists connected USB/wireless devices with primary-phone marker; shows a disabled placeholder when none is connected.
- **Auto-open on connect**: launches the primary phone automatically when a device is detected if enabled; tray check item syncs with config.
- **Instant show/hide**: left-click tray icon or global hotkey (default `Alt+.`) finds the scrcpy window via `EnumWindows` and uses `ShowWindow` / `SetForegroundWindow` without disconnecting the session; tray icon switches to the red `app_icon_hidden.ico` while hidden.
- **Per-device window positions**: records each device's window coordinates into `ScrcpyWindowPositions` and passes `--window-x/--window-y` on next launch when still inside the virtual screen.
- **Robust cold start**: resolves `ScrcpyExePath` → app-dir `scrcpy\scrcpy.exe` → `PATH` → common locations; passes `["-s", serial]` as separate args when `ScrcpySerial` is set, splits `ScrcpyArgs` into individual args, sets `current_dir` to scrcpy's directory, and captures `stderr` to show a clear error card within 3 seconds if scrcpy exits non-zero.
- **Tunable video and control**: Settings offers render driver (`--render-driver`) dropdown, `--video-bit-rate` with unit hint (e.g. `15M`), codec/audio/max size/fps/keyboard/mouse/window options; defaults are `--turn-screen-off --keep-active --stay-awake --no-audio --no-clipboard-autosync --window-height=1080`.
- **Bundled in Full edition**: installs the latest official win64 portable scrcpy into `{app}\scrcpy\` (`scrcpy.exe`, `scrcpy-server`, `adb.exe` and DLLs); Slim edition uses an existing local scrcpy.

### MD3E global theme standard and 13 presets

- **Default theme: Cloud Blue** — replaces the old deep purple with a softer, one-step-lighter MD3E palette (Light primary Tone 48–52, primary-container Tone 92–94, page background Tone 95–96).
- **13 built-in presets**: Cloud Blue, Soft Lavender, Dusty Rose, Peach Coral, Soft Amber, Sage Green, Mint Teal, Mist Cyan, Periwinkle Indigo, Soft Lilac, Soft Olive, Warm Sand and Monochrome (pure achromatic, chroma = 0). Each presets Light/Dark primary, on-primary, primary-container, on-primary-container, background and card colors.
- **Strict surface polarity**: Light card pages use the preset's tinted Light background with pure white `#FFFFFF` cards/inputs/group rows; Dark card pages use the preset Dark background and Dark card, while floating layers (toasts / dropdown menus / shutdown pill) use `#2B2930` (`#2A2A2D` for Monochrome). No borders, no dividers, no shadows on resting cards; floating shadow alpha 0.08 in Light / 0.32 in Dark.
- **Settings → Appearance & Theme**: top Connected ButtonGroup for Light/Dark mode (Follow system / Light / Dark); below it, 13 circular swatches (28px, 8px gap, 7 equal-width columns filling the available width; the 6 swatches on row 2 align with row 1) showing the current mode's primary colors, with a 2px outer primary ring and 14px check mark when selected, plus a Chinese-name tooltip on hover.
- **Instant global switch**: clicking a mode or swatch hot-reloads every open window, toast and shutdown pill immediately and persists `ThemeMode` / `ThemePreset` to `md3_config.json` — no restart required.

### Send to phone (KDE Connect)

- Native Rust invokes `kdeconnect-cli` with UTF-8 pipes and `CREATE_NO_WINDOW`, replacing the old flashing `.bat`.
- Explorer **Send to → 发送到手机** calls `md3-notify.exe --send <file>`.
- Instantly shows a sticky MD3E morph-loading card with filename and size while a background thread shares the file; the same card transitions to a green success card or red error card — no fake percentage.
- The KDE Connect tab lazily loads devices asynchronously only when opened (compatible with Store `WindowsApps` paths), with manual refresh, Device ID / display name and send-card duration settings.

### External tools: dedicated Syncthing settings page / Sunshine

- **Dedicated Syncthing settings page** (6th Settings tab): talks directly to the local Syncthing REST API, auto-reads the API key and listen address from `config.xml` (with an optional manual API-key override); all HTTP requests run on background threads without blocking the UI. Shows live status (Running / Not running / Connection failed) with Start / Stop / Restart / Refresh / Open Web UI, displays the local Device ID with one-click copy, lists sync folders (label, folder ID, path, type, live state: Idle / Syncing / Paused / Error, shared devices) with Rescan, Pause / Resume, Edit and Remove (confirmation required; removes config only and never deletes disk files). Add/Edit folder lets you pick a local directory, auto-generate or edit the Folder ID, choose the sync type and paired devices to share with, and defaults to the Fast bidirectional sync preset (`sendreceive`, `fsWatcherEnabled=true`, `fsWatcherDelayS=1`, `ignoreDelete=false`, `versioning.type=""`), plus a one-click Apply Fast Preset button when editing. Paired devices show live online/offline state with add/remove; pending device pairing and folder sharing requests appear inline with one-click Accept (choose local path first; fast preset applied) or Ignore.

- Tray **外部工具 (External tools)** submenu groups third-party integrations: Syncthing and Sunshine.
- **Syncthing**: does not reimplement sync; silently starts/stops the user's local `syncthing.exe` with `--no-browser --no-console` and `CREATE_NO_WINDOW`, preserving existing config directory and device pairings. Supports Start/Stop Syncthing and Open Syncthing console; opening the console starts Syncthing if needed and waits for the web port, showing a clear error card on failure; graceful shutdown via local REST API on exit with forced fallback.
- Lookup order: `SyncthingExePath` → app-dir `syncthing.exe` → `PATH` → `%LOCALAPPDATA%\Syncthing`, SyncTrayzor locations, etc. Full edition bundles `syncthing.exe` in the app directory.
- **Sunshine**: probes `SunshineService` state (running/stopped/paused/pending/not installed/unknown), opens its web console and starts/stops/restarts the service; elevation via `ShellExecuteW("runas")` only when a service control is clicked, so MD3 Notify stays non-admin.

### Shutdown timer and countdown pill

- Tray **定时关机 (Shutdown timer)** submenu: 1 / 5 / 15 / 30 minutes, 1 / 2 hours, Shut down now (with confirmation), Cancel shutdown.
- Shows a frameless topmost pill at the bottom-right of the primary work area with theme page background, click-through input, a single-line stopwatch icon and monospaced countdown (icon turns error color under 5 minutes); no close button, cancel via tray "Shutdown → Cancel"; tray menu title stays in sync and a reminder toast appears during the last 60 seconds.
- The timer is managed by the app and calls `shutdown.exe /s /t 0` with `CREATE_NO_WINDOW` at zero; exiting/restarting/cancelling cleans up timers and UI and leaves no scheduled shutdown behind.

### Settings window

- Created on demand from tray **设置...** and destroyed on close for low memory — never pre-warmed.
- Six tabs: **Mirroring**, **Video & Control**, **Notification Cards**, **Apps & Actions**, **KDE Connect**, **Syncthing**, covering every config option; resizable by window border and remembers window size.
- Bottom actions: **Cancel**, **Apply** (save and take effect without closing), **Save** (save and close).
- Includes primary serial + ADB device dropdown/refresh, auto-open, multi-device toggle, scrcpy/adb paths, common mirroring flags, render driver / bitrate hint, toast timings/sounds, history limit, watched apps, watched folders (native folder picker + auto-growing multiline path editor), Telegram/SyncTrayzor paths, KDE device selection, the dedicated Syncthing page (paths / home dir / web URL / API key / auto-start / folder and device management), Follow system font, preview other notification and preview send-file animation, etc.
- Changes persist to `md3_config.json`; auto-start state is synced both ways with the tray item (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).

### Tray menu and everyday behavior

- Left-click toggles mirroring; right-click opens grouped menu:
  - **Mirroring**: Open phone mirroring, Mirror specific device, Auto-open on connect
  - **Notifications**: View notification history, Clear notification history, Pause clipboard notifications, Pause other notifications, Mute sounds, Test other notification, Test send-file animation
  - **Settings...**
  - **External tools**: Syncthing, Sunshine
  - **Shutdown timer**
  - **System**: Start with Windows, Open install/config folder, Open config file, Restart app
  - **Exit**
- Single instance; auto-start enabled by default and synchronized on launch; install/config folder and config file are directly reachable from the tray.
- Tray and Settings share the same test notification / test send animation implementation so previews match real cards.
- Custom scrcpy window title accepts spaces-only values and passes them as a separate argument (empty uses scrcpy default).

### Follow system UI font (noMeiryoUI compatible)

- Settings → Apps & Actions → Interface & Font → **Follow system UI font (noMeiryoUI compatible)**, disabled by default; toggling saves immediately and notes that **restart is required**.
- When enabled, startup reads the full `LOGFONTW` from `SystemParametersInfoW(SPI_GETNONCLIENTMETRICS).lfMessageFont` and first resolves it with the official DirectWrite `IDWriteGdiInterop::CreateFontFromLOGFONT` (handles GDI full names with weight suffixes such as `Microsoft YaHei UI Semibold` or `鸿蒙黑体 SemiBold`). Only if that fails does it scan the system font collection by `FULL_NAME`, `WIN32_FAMILY_NAMES + WIN32_SUBFAMILY_NAMES`, and family names with style suffixes stripped.
- Resolves both family and actual weight: prefers the `en-US` family name and lifts normal UI weights to at least `resolved_weight` via `max(original MD3E weight, system weight)` when `resolved_weight > 400`; vector Path icons are unaffected.
- Overwrites `system_font.log` next to `md3_config.json` on each launch with `raw_logfont_face`, `raw_lf_weight`, `matched_en_us`, `matched_localized`, `resolved_family`, `resolved_weight`, `resolve_method`, `fallback_used`, `reason` and `font_source`.

## Configuration and data files

All data lives next to `md3-notify.exe` (by default `%LOCALAPPDATA%\MD3Notify` after installation):

| File | Description |
| --- | --- |
| `md3_config.json` | Main configuration; preserves legacy fields and `_说明_*` comment keys, missing keys use defaults |
| `notify_history.json` | Notification/clipboard/folder history, 50 items by default |
| `system_font.log` | Startup system-font diagnostic log, overwritten each launch |
| `pixel_warm_soft.wav` | Default notification sound, replaceable or configurable |

Key configuration fields (Settings and `src/config.rs` are authoritative):

| Field | Default | Description |
| --- | --- | --- |
| `CardPosition` | `"BottomRight"` | Toast placement |
| `ClipDisplayMs` | `1500` | Clipboard toast duration (ms) |
| `NotifDisplayMs` | `3000` | Other notification toast duration (ms) |
| `SendSuccessMs` | `2600` | Send success toast duration (ms) |
| `MaxStackedToasts` | `5` | Maximum simultaneous cards |
| `HistoryMaxItems` | `50` | History size limit |
| `AutoStart` | `true` | Start with Windows (HKCU Run synced) |
| `AutoOpenScrcpy` | `true` | Auto-open mirroring on connect |
| `AllowMultiScrcpy` | `true` | Allow multiple devices at once |
| `ScrcpySerial` | `""` | Primary device serial |
| `ScrcpyArgs` | `"--turn-screen-off --keep-active --stay-awake --no-audio --no-clipboard-autosync --window-height=1080"` | scrcpy arguments |
| `ToggleHotkey` | `"Alt+."` | Global show/hide mirroring hotkey; empty disables |
| `ScrcpyWindowPositions` | `{}` | Per-device saved scrcpy window positions |
| `WatchFoldersEnabled` | `true` | Enable folder monitoring |
| `WatchFolders` | `[]` | Monitored folders |
| `WatchedApps` | `["KDE Connect","kdeconnect","AyuGram","Telegram","SyncTrayzor"]` | Apps whose system notifications are captured |
| `SyncthingExePath` | `""` | Custom syncthing.exe path; empty auto-detects |
| `SyncthingWebUrl` | `"http://127.0.0.1:8384"` | Syncthing web / REST URL; when empty or default, auto-reads the listen address from `config.xml` |
| `SyncthingHomeDir` | `""` | Optional `--home` data/config directory; empty auto-detects `%LOCALAPPDATA%\Syncthing` etc. |
| `SyncthingApiKey` | `""` | Optional REST API key override; empty auto-reads `<apikey>` from `config.xml` (never logged) |
| `AutoStartSyncthing` | `false` | Start Syncthing on launch |
| `FollowSystemFont` | `false` | Follow system UI font (restart required) |
| `ThemeMode` | `"system"` | `system` / `light` / `dark` |
| `ThemePreset` | `"cloud_blue"` | Theme color preset ID (13 built-in presets, default Cloud Blue) |
| `PauseClipboardNotifications` | `false` | Pause clipboard notifications |
| `PauseOtherNotifications` | `false` | Pause other notifications |
| `MuteNotificationSounds` | `false` | Mute notification sounds |

## Build and release

- Requirements: Windows + Rust stable; `cargo build --release` produces native `target\release\md3-notify.exe`.
- Cross-check: `cargo check --offline --target x86_64-pc-windows-gnu` (kept at 0 warnings).
- Slint UI lives in `ui/`, tokens and shared components under `ui/theme/` and `ui/components/`; all in-app icons use an embedded subset of official Material Symbols Rounded (M3E) paths. Slint builds with femtovg only by default for a smaller binary; to build a software-rendered edition (lower GPU driver memory), run `cargo build --release --locked --no-default-features --features renderer-software`.
- `.github/workflows/build-rust.yml` builds on pushes to `feat/rust-rewrite` / `main` and uploads the `md3-notify-rust-windows-x64` artifact.
- `.github/workflows/release-installer.yml` runs on `v*` tags whose version matches `Cargo.toml` (e.g. `v2.5.0`): fetches the latest official scrcpy win64 and Syncthing windows-amd64, builds Full and Slim installers, runs silent-install smoke tests, generates `SHA256SUMS.txt` and publishes a public GitHub Release. `workflow_dispatch` performs an artifact-only dry run without publishing.
- Full module notes, changelog and build switches are kept in [README.rust.md](README.rust.md).

## Uninstall

Uninstall **MD3 Notify (Rust)** from Windows **Settings → Apps** (shown as `MD3 Notify (Rust) 完整版` or `MD3 Notify (Rust) 精简版`). User configuration `md3_config.json` and `notify_history.json` are preserved by default; delete `%LOCALAPPDATA%\MD3Notify` manually if you want a clean removal.

## FAQ

- **Full or Slim?** Pick Full for an out-of-the-box setup with the latest scrcpy and Syncthing. Pick Slim if you already have scrcpy / Syncthing or only need notifications, clipboard, history and the shutdown timer.
- **Files locked during upgrade?** The installer terminates `md3-notify.exe`, `scrcpy.exe`, `adb.exe` and `syncthing.exe` automatically. If another process still locks files, terminate it and retry.
- **Both old PowerShell tray and 2.0 tray appear?** Exit and uninstall old 1.x first. 2.0 is an independent Rust application and reuses the existing config and history.
- **scrcpy cold start fails?** Verify `ScrcpySerial` (or leave it empty for default device) and check the error toast containing the key stderr line, or configure `ScrcpyExePath` / `AdbPath` in Settings. With multiple ADB devices connected, set a primary serial or choose a device from tray **Mirror specific device**.
- **Syncthing console won't open?** Make sure Full edition is installed or set `SyncthingExePath` in Settings. The app tries to launch Syncthing and waits for the web port, showing an explicit error toast if it fails.
- **Enabled Follow system font but nothing changed?** Restart the app; check `config_follow_system_font`, `raw_logfont_face`, `resolved_family`, `resolved_weight` and `resolve_method` in `system_font.log` next to `md3_config.json`.
- **Why do toasts not appear in taskbar / Alt+Tab?** By design: notification cards and the shutdown pill are no-activate tool overlays that avoid stealing taskbar space and input focus.

## License

MIT. scrcpy and Syncthing bundled with the Full edition remain under their respective open-source licenses (see `LICENSE.txt` files in the install directory).
