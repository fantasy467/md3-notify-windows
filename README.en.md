# MD3 Notify for Windows

English | [简体中文](README.md)

A lightweight **Material Design 3** notification, clipboard, and phone-mirroring suite for Windows built with **PowerShell 5.1 + WPF**. It brings smooth stacked toast cards, a virtualized notification & clipboard history, multi-app notification takeover (KDE Connect / Telegram / SyncTrayzor), a minimal clipboard editor, right-click file sending to Android, and built-in **`scrcpy` mirroring with a tabbed settings UI**.

## Preview

| Phone notification card | Clipboard editor | MD3 notification history | Tray context menu |
| :---: | :---: | :---: | :---: |
| <img src="screenshots/notification-card.png" alt="Phone notification card" width="250"> | <img src="screenshots/clipboard-editor.png" alt="Clipboard editor" width="200"> | <img src="screenshots/notification-history.png" alt="MD3 notification history" width="170"> | <img src="screenshots/tray-menu.png" alt="Tray context menu" width="120"> |

### Settings Window (5 Tabs)

| Mirroring | Video & Control | Notification Cards | Apps & Actions |
| :---: | :---: | :---: | :---: |
| <img src="screenshots/settings-mirroring.png" alt="Settings · Mirroring" width="190"> | <img src="screenshots/settings-video-control.png" alt="Settings · Video & Control" width="190"> | <img src="screenshots/settings-notification-cards.png" alt="Settings · Notification Cards" width="190"> | <img src="screenshots/settings-apps-actions.png" alt="Settings · Apps & Actions" width="190"> |

## Highlights

### 1. Material Design 3 Toast Cards
- **Automatic Light / Dark Theme**: Follows Windows `AppsUseLightTheme` with unified Surface Container palettes, `Roboto` typography, and `Material Symbols Rounded` icons (with automatic vector-path fallback).
- **Crisp High-DPI Rendering**: Per-Monitor V2 DPI aware, using `TextFormattingMode="Ideal"`, `ClearType`, and `UseLayoutRounding="True"`, inheriting Windows system message fonts (fully compatible with **noMeiryoUI** and Emoji fallback).
- **Smooth Card Stacking**: Supports `BottomRight`, `TopRight`, and `TopCenter` placement (up to 5 simultaneous cards), pushing older cards smoothly with `CubicEase EaseOut`. Hover pauses auto-dismiss; clicking triggers the relevant app action.
- **Gentle Notification Sound**: Bundles `pixel_warm_soft.wav` with per-type toggles and one-click mute from the tray.

### 2. Fast Virtualized History Window (Left-Click Tray Icon)
- **Native UI Virtualization**: Powered by a compiled C# view model (`Md3HistoryCardVm`), WPF `ListBox` with `VirtualizingStackPanel` recycling, and a compiled XAML `DataTemplate` for smooth tab switching and low memory usage.
- **Window Reuse & Idle Pre-Warm**: Closing hides (`Hide()`) the window instead of destroying it, and a one-shot idle pre-warm 1.5s after launch makes even the first open feel instant.
- **Dynamic Auto-Wrapping Filter Chips**: Uses a `WrapPanel` of pill chips with tabular numerals (`tnum`). Besides `All`, `Phone Notifications`, and `Clipboard`, dedicated filter groups are automatically created for apps in `WatchedApps` (`Telegram` and `SyncTrayzor` built in).
- **MD3E 3-Slot Compact Cards**: Leading type icon, full-width content (redundant clipboard label hidden), right-aligned compact timestamp (`HH:mm` today / `MM-dd HH:mm` earlier), and a copy icon button. **Click anywhere on a card to edit**.
- **Local Persistence**: Saved in `notify_history.json` (200 items max by default, optional `Source` field, backward-compatible with older records).

### 3. Minimal Clipboard Editor
- Clean 3-row layout: source header with **Save as TXT** / **Done** actions, rounded editor box, and footer with character count and shortcut hints.
- `Ctrl+Enter` / **Done** writes back to clipboard, `Esc` cancels, and window size is remembered in `editor_state.json`.

### 4. Multi-App Notification Takeover & Smart Actions
- **KDE Connect**: Captures phone notifications from Windows Action Center; clicking opens/focuses your primary phone's `scrcpy` window.
- **Telegram / AyuGram**: Grouped under `Telegram`; clicking restores or launches the desktop client (supports `TelegramExePath` and `tg://` fallback).
- **SyncTrayzor**: Grouped under `SyncTrayzor`; clicking opens your sync folder directly (default `E:\截图`, customizable via `SyncTrayzorFolder`; leave empty to open the app instead).
- **Extensible**: Add any Windows toast display name to `WatchedApps` in `md3_config.json` to capture, group, and click-to-focus it automatically.

### 5. Integrated `scrcpy` Mirroring & Settings UI
- **Auto-Bundled Portable Sidecar**: GitHub Actions automatically fetches the latest `Genymobile/scrcpy` Windows 64-bit release into `scrcpy\` inside the installer. `Resolve-ScrcpyExe` checks the bundled folder first before falling back to `ScrcpyExePath`, `PATH`, or `WinGet`.
- **Primary Phone & Multi-Device Control**: Pick a **Primary Phone** (`ScrcpySerial`). Once set, **Open Phone Mirroring**, notification clicks, and **Auto-Open on Connect** only launch/focus your primary phone; secondary devices (e.g., a test phone) can be opened individually from the tray **Mirror Specific Device ▸** submenu.
- **Auto-Open on Connect**: Checks connected `adb` devices 2.5s after launch and polls every 5s. Manually closed windows stay closed until the device disconnects and reconnects.
- **3-Tab MD3 `scrcpy` Settings Window**: Configure everything visually with live persistence to `md3_config.json` and a **Save & Restart Mirroring** action:
  - **General & Window**: Primary phone, auto-open, `--turn-screen-off`, `--stay-awake`, `--power-off-on-close`, `--always-on-top`, `--window-borderless` (off by default on Windows), `--fullscreen`, `--disable-screensaver`, `--show-touches`, window height (default `1080`), window title.
  - **Video & Audio**: `--no-audio` (on by default), `--audio-dup`, audio source, `--max-size`, `--max-fps`, `--video-bit-rate`, video codec (H.264 / H.265 / AV1), rotation.
  - **Control & Advanced**: `--no-clipboard-autosync` (on by default so KDE Connect handles clipboard sync cleanly), `--no-control`, `--no-mouse-hover`, `--no-power-on`, keyboard/mouse mode (`sdk` / `uhid` / `aoa` / `disabled`), shortcut modifier, and freeform extra args.

### 6. KDE Connect File Sharing & Reliability
- **Send to → Send to Phone**: Right-click any file to send via KDE Connect with an MD3 progress card, offline check, and multi-device picker.
- **Truly Hidden Startup**: Launched via `wscript.exe` + `run_hidden.vbs` to prevent Windows Terminal flash windows.
- **Crash Guard & Logging**: Global WPF `DispatcherUnhandledException` and `AppDomain.UnhandledException` handlers log stack traces to `crash.log`, and `scrcpy` launch/exit logs are written to `scrcpy_error.log`.

## Requirements

- Windows 10 / 11 (uses built-in **PowerShell 5.1 + WPF**, no extra runtime needed)
- *Optional*:
  - **KDE Connect** for phone notifications, cross-device clipboard, and right-click file sharing
  - **USB / Wireless Debugging** authorized on Android for `scrcpy` mirroring

## Installation

### Option 1: Installer (Recommended)
Download the latest `MD3Notify-Setup-vX.Y.exe` from [Releases](https://github.com/fantasy467/md3-notify-windows/releases):
- Installs to `%LOCALAPPDATA%\MD3Notify` (**no admin rights required**).
- Automatically bundles `MaterialSymbolsRounded.ttf` and the latest `scrcpy`.
- Upgrading stops the previous instance first and preserves `md3_config.json`, `notify_history.json`, and `editor_state.json`.
- Configures autostart and the **Send to Phone** context menu entry; uninstall anytime from Windows **Settings → Apps**.

### Option 2: Portable Script
1. Extract to a fixed folder (e.g., `D:\MD3Notify`).
2. Double-click **`一键安装.bat`** (later, double-click `run_hidden.vbs` or use **Restart Script** from the tray).

## Configuration (`md3_config.json`)

| Key | Description | Default |
| --- | --- | --- |
| `CardPosition` | `BottomRight` / `TopRight` / `TopCenter` | `"BottomRight"` |
| `TopOffsetPx` | Top margin in pixels for top positions | `42` |
| `EdgeOffsetPx` | Edge offset in pixels | `6` |
| `ClipDisplayMs` | Clipboard toast duration (ms) | `1500` |
| `NotifDisplayMs` | Notification toast duration (ms) | `3000` |
| `SendSuccessMs` | File-send success card duration (ms) | `2600` |
| `CornerRadius` | Card corner radius | `20` |
| `NotifSoundEnabled` | Enable sound for phone notifications | `true` |
| `ClipSoundEnabled` | Enable sound for clipboard updates | `false` |
| `NotifSoundFile` | Relative filename or full `.wav` path | `"pixel_warm_soft.wav"` |
| `DeviceId` | Default KDE Connect device ID (optional) | `""` |
| `DeviceLabel` | Display label shown during file send | `"My Phone"` |
| `WatchedApps` | Toast display names captured and auto-grouped | `["KDE Connect", "AyuGram", "Telegram", "SyncTrayzor"]` |
| `TelegramExePath` | Optional custom path for Telegram / AyuGram | `""` |
| `SyncTrayzorFolder` | Folder opened when clicking SyncTrayzor toasts | `"E:\\截图"` |
| `PhoneScrcpyEnabled` | Enable `scrcpy` integration | `true` |
| `AutoOpenScrcpy` | Automatically launch mirroring on ADB connect | `true` |
| `ScrcpyExePath` | Optional custom `scrcpy.exe` path | `""` |
| `ScrcpySerial` | Primary phone serial or `IP:port` | `""` |
| `ScrcpyArgs` | Default `scrcpy` CLI arguments | `"--turn-screen-off --stay-awake --no-audio --no-clipboard-autosync --window-height=1080"` |

## License

MIT
