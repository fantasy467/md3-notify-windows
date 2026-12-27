# MD3 Notify

English | [简体中文](README.md)

**MD3 Notify is a native Windows tray utility that unifies system notifications, clipboard history and text editing, folder monitoring, phone notifications and file sharing, scrcpy phone mirroring, Syncthing management and a shutdown timer in one clean Material Design 3 interface.**

It is written in **Rust + Slint 1.19.1 + windows-rs** with no WebView2, Electron, Tauri or Qt runtime. A single native executable calls Windows APIs directly for fast startup, low overhead and zero console windows.

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)](#requirements)
[![Rust](https://img.shields.io/badge/Rust-native-000000?logo=rust&logoColor=white)](#technical-highlights)
[![Slint](https://img.shields.io/badge/UI-Slint%201.19.1-2379F4)](#technical-highlights)
[![License](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/fantasy467/md3-notify-windows?label=release)](https://github.com/fantasy467/md3-notify-windows/releases)

## What can it do?

| Need | What MD3 Notify provides |
| --- | --- |
| Ugly or easily missed Windows notifications | Turns notifications from watched apps (KDE Connect, Telegram, AyuGram, SyncTrayzor and custom apps) into unified Material 3 toast cards with history, search and alert sounds |
| Looking up something copied earlier | Clipboard history plus a built-in multi-line clipboard editor; save & copy, save as TXT, and optionally register as the Windows default `.txt` viewer/editor |
| Noticing new files in screenshot/download folders | Monitors multiple folders (optionally subfolders) and shows a toast + history entry for new files |
| Handling phone notifications on the PC | Captures KDE Connect phone notifications and shows long text; clicking a phone notification while not mirroring automatically starts scrcpy |
| Controlling several phones at once | scrcpy manager with concurrent multi-device mirroring, per-device window positions, hotkey/tray show/hide and extensive video/audio/control options |
| Sending PC files to the phone | Explorer context menu **Send to → Send to phone**; an immediate loading card updates in place to a green success or red failure card |
| Managing Syncthing without SyncTrayzor | Dedicated Syncthing settings page: start/stop/restart, folders, “fast bidirectional” preset, paired devices and pending requests |
| A clean shutdown timer | Tray timer presets (1/5/15/30 min, 1/2 h, immediate, cancel) with a click-through countdown capsule at the bottom-right corner |
| A consistent, good-looking desktop look | 13 MD3E theme presets, automatic light/dark mode, adjustable notification font size and 24 notification sounds including original single/double chimes |

## Download and install

Get the latest installer from [Releases](https://github.com/fantasy467/md3-notify-windows/releases). Every public release provides two Inno Setup installers:

| Edition | Installer | Description |
| --- | --- | --- |
| Full | `MD3Notify-Rust-Full-Setup-v2.6.1.exe` | Bundles the latest official scrcpy portable win64 build and Syncthing windows-amd64; ready out of the box |
| Slim | `MD3Notify-Rust-Slim-Setup-v2.6.1.exe` | No bundled third-party tools; auto-detects local scrcpy / Syncthing or lets you set paths in Settings |

- Installs to `%LOCALAPPDATA%\MD3Notify` by default, no administrator rights required.
- Both editions share the same AppId and install directory, so you can upgrade or switch in place. Installing Slim over Full removes bundled scrcpy / Syncthing.
- The installer stops running `md3-notify.exe`, `scrcpy.exe`, `adb.exe`, `syncthing.exe` before upgrading and preserves `md3_config.json` / `notify_history.json`.
- Creates Start Menu shortcuts and the Explorer **Send to → Send to phone** shortcut.
- Releases include `SHA256SUMS.txt`.

### Requirements

- Windows 10 1809+ / Windows 11 (x64)
- Windows notification access for system notification capture (request it in Settings → System & Appearance → Notification access)
- Windows KDE Connect (`kdeconnect-cli`) for phone notifications, clipboard sync and Send to phone
- Full edition bundles scrcpy and Syncthing; Slim edition only affects those tools, all other features work normally

### Upgrading from 1.x (PowerShell) or older 2.x

- 1.x was PowerShell + WPF; 2.x is a separate native Rust app. Uninstall 1.x before installing 2.x to avoid two tray processes.
- `md3_config.json` and `notify_history.json` stay compatible; newer 2.x releases install directly over older ones.

## Quick start

1. Install and launch MD3 Notify; a tray icon appears, and auto-start on sign-in is enabled by default.
2. Grant notification access: tray menu → Settings → **System & Appearance** → **Notification listening & takeover** → **Request again**.
3. Settings uses a left sidebar:
   - **Mirroring & display**: Mirroring, Quality & Audio, Window & Controls
   - **Notifications & system**: Notification Cards, System & Appearance
   - **Services**: KDE Connect, Syncthing
4. To send files to your phone, pick a default device in **KDE Connect**, then right-click any file → **发送到 → 发送到手机**.
5. To open `.txt` files with MD3 Notify from anywhere: **System & Appearance → Clipboard & TXT files → Windows default TXT editor → Set as default**, then choose **MD3 Notify** in the Windows dialog (Windows requires one manual confirmation).

## Features

### Notification cards and sounds

- Unified toast cards for Windows system notifications from watched apps, clipboard updates, new watched-folder files, Send-to-phone progress/result and test previews.
- Normal cards follow the selected theme page background (`Theme.page-bg`); success/error cards keep green/red state containers. Configurable position, width, gap, corner radius, edge/top offsets, max stacked count, same-key replacement, sticky pin-to-bottom, disable animations and notification font size (10–24 px).
- Fixed 8-slot stack animated by Rust with real-time exponential easing: cards slide in from below, existing cards move smoothly, exit fades before recycling. Win32 window geometry stays fixed during animation.
- Transparent window areas are truly click-through across processes; moving the pointer over a card enables hover/click interaction (hover pauses countdown and reveals the close button).
- Long phone/system notifications allow 2 title lines and up to 12 body lines; body limit is 1200 characters so most notifications are shown in full.
- Per-source notification controls under **Notification Cards → Source switches, duration & sounds**: each source (KDE Connect, Telegram, AyuGram, SyncTrayzor, Clipboard, Folder Monitor, Send to phone, Other apps) has an enable switch, duration in seconds and sound preset; global mute is in the same group.
- 24 sound presets: default file, 6 Windows system notifications, 6 original single-chime presets, 6 original double-chime presets and mute. Single/double chimes include natural decay tails; selecting a preset previews it immediately.
- Click actions: folder cards reveal/open the file; clipboard cards use the configured action (built-in editor, copy only, or default TXT app); clicking a KDE Connect phone notification restores an existing mirror window or starts scrcpy when not mirroring; other notifications focus their source app.

### Clipboard, history and TXT editor

- Event-driven clipboard monitoring ignores empty text and consecutive duplicates; separate switch, duration and sound.
- Searchable history window (default 50 items) for clipboard, notifications and folder events; remembers position and size.
- Built-in clipboard editor with multi-line editing, `Ctrl+Enter` save & copy, `Esc` close, **Save as TXT**, and remembered window size.
- **Windows default TXT viewer/editor**: registers the app under HKCU capabilities/OpenWith and opens the Windows default-apps UI for confirmation. Once selected, opening any `.txt` from Explorer or other apps launches a standalone lightweight text editor (no tray/background services) with `Ctrl+Enter` save, `Esc` close and Save As.
- Reads UTF-8, UTF-8 BOM, UTF-16 LE/BE and system ANSI files; saves as UTF-8 with BOM for Notepad compatibility. Also supports `md3-notify.exe --edit-txt <file>` or passing a `.txt` path directly.

### scrcpy phone mirroring

- Independent scrcpy instance per device serial: starting a second phone never kicks out the first; each device remembers its own window position.
- Tray left-click or global hotkey (default `Alt+.`) toggles mirroring visibility without disconnecting. Tray icon states: blue when inactive, yellow when active, red when hidden.
- Auto-mirror on device connection, primary device serial, ADB device refresh/picker, custom scrcpy.exe / adb.exe paths.
- Extensive scrcpy 5.x options across two sidebar pages: bitrate/codec/CBR/fps/max size/render driver/hardware decoder/custom args/audio/recording/camera/virtual display, plus window/control/input/OTG/TCP-IP/tunnel options and a free-form extra arguments field.

### KDE Connect Send to phone

- Native `kdeconnect-cli` invocation with `CREATE_NO_WINDOW`.
- Shows a sticky loading card immediately (file name/size + MD3E ring animation), shares on a background thread, then updates the same card in place to a green success or red failure card.
- Separate file-transfer notification switch, success duration, failure duration and sound preset; turning file-transfer notifications off makes `--send` run silently.

### Syncthing page

- Direct local REST API, API key/address read from `config.xml` (optional manual key override; never logged).
- Service status (running/stopped/connection failed), start/stop/restart/refresh/open web UI and copy Device ID.
- Folder list with status, rescan, pause/resume, edit and remove (configuration only, never deletes files); add/edit form with folder picker, auto Folder ID, sync type and share-device selection; one-click **fast bidirectional** preset (`sendreceive`, `fsWatcherEnabled=true`, `fsWatcherDelayS=1`, `ignoreDelete=false`, no versioning).
- Paired devices online/offline status, add/remove, and pending device/folder requests with accept/ignore.

### Shutdown timer capsule

- Tray presets: 1/5/15/30 minutes, 1/2 hours, immediate shutdown (with confirmation) and cancel.
- Frameless theme-background capsule about 6dp from the work-area right edge and taskbar; no focus stealing, no taskbar/Alt+Tab entry, full mouse click-through.
- Monospace countdown text; warning icon uses error color under 5 minutes; reminder card in the final 60 seconds.

### Settings, themes and fonts

- Sidebar navigation with grouped white cards, switches aligned on the right, compact widths for short numeric fields, flexible widths for long paths/commands, and lighter hint/placeholder colors distinct from entered values.
- 13 soft-light MD3E theme presets, system/light/dark mode, instant global switching, Material Symbols Rounded vector icon subset.
- Optional system UI font following (noMeiryoUI compatible) via DirectWrite GDI Interop with `system_font.log` diagnostics.
- Auto-start is enabled by default and stays synchronized between Settings and the tray menu.

### Tray menu and hotkey

- Tray left-click: toggle mirroring visibility.
- Tray right-click: mirroring controls; **Notifications** submenu (view/clear history, pause clipboard notifications, pause other app notifications, mute sounds, test notification, test send-file animation); Settings; External tools (Syncthing, Sunshine); Shutdown timer; System (auto-start, open folders/config, restart, exit).

## Technical highlights

- Pure native **Rust + Slint 1.19.1 + windows-rs**; single executable, no WebView2/Electron/Tauri/Qt.
- Event-driven clipboard listener (`AddClipboardFormatListener`), WinRT notification listener, `ReadDirectoryChangesW` folder watcher and `RegisterHotKey`; background process launches use `CREATE_NO_WINDOW`.
- Native floating windows use `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`, hidden owner + `ITaskbarList::DeleteTab`, DWM rounded corners; toast transparent regions use layered click-through styling.
- All theme colors, typography, shapes and motion tokens live in `ui/theme/tokens.slint`; reusable components under `ui/components/`.
- Detailed historical development notes are in [README.rust.md](README.rust.md).

## Data files

Stored next to `md3-notify.exe` (default `%LOCALAPPDATA%\MD3Notify`):

| File | Purpose |
| --- | --- |
| `md3_config.json` | Main configuration; missing fields use defaults and legacy keys remain compatible |
| `notify_history.json` | Notification / clipboard / folder history (default max 50 items) |
| `system_font.log` | System font resolution diagnostics (overwritten each launch) |
| `pixel_warm_soft.wav` | Default alert sound file; may be replaced or changed in Settings |

## Build

- Windows + Rust stable: `cargo build --release --locked` → `target\release\md3-notify.exe`.
- Cross-check on other OS: `cargo check --offline --target x86_64-pc-windows-gnu` (must stay warning-free).
- CI: `.github/workflows/build-rust.yml` builds on pushes; `.github/workflows/release-installer.yml` builds Full + Slim installers, checksums and a public GitHub Release when a `v*` tag matching `Cargo.toml` is pushed (e.g. `v2.6.1`).

## FAQ

- **Does it replace the Windows notification center?** No. It reads new notifications through Windows notification access and displays its own cards; the system notification center continues to work.
- **Why does “Set as default TXT editor” still ask for confirmation?** Windows 10/11 protects `.txt` UserChoice associations against silent changes. The app registers itself and opens the system default-apps UI; you confirm once.
- **Do toast cards block apps underneath?** No. When the pointer is not over a card, the transparent window region clicks through to underlying apps; only the card area is interactive.
- **Why aren't cards in the taskbar or Alt+Tab?** They are focusless `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` overlays by design.
- **Full or Slim?** Choose Full for bundled up-to-date scrcpy and Syncthing; choose Slim if you already have them or only need notifications, clipboard, TXT editor and shutdown timer.
- **Mirroring failed to start?** Check scrcpy.exe/adb.exe paths, device connection, and primary/selected device when multiple phones are attached.
- **Syncthing cannot connect?** Make sure the Full edition is installed or set `syncthing.exe` path in Settings and refresh; API key auto-reads from `config.xml` when left empty.

## License

MIT. scrcpy and Syncthing bundled in the Full installer retain their respective open-source licenses (see `LICENSE.txt` files in the install directory).