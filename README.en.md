# MD3 Notify for Windows

[简体中文](README.md) | English

A lightweight, zero-dependency Windows PowerShell notification toolkit featuring **Material Design 3** white rounded cards, smooth multi-card stacking animations, a quick clipboard editor, local notification history, and gentle notification sounds.

> **Recommended: [KDE Connect for Android (Shizuku Edition)](https://github.com/fantasy467/kdeconnect-android-shizuku)** — an enhanced Android fork with automatic background clipboard sync on Android 10+ via Shizuku. It keeps all standard KDE Connect features and pairs nicely with this project's notification forwarding and cross-device clipboard workflow. On desktop, use the [official Windows version of KDE Connect](https://github.com/KDE/kdeconnect-kde).

## Preview

| Clipboard notification card | Clipboard editor | MD3 notification history |
| :---: | :---: | :---: |
| <img src="screenshots/notification-card.png" alt="Clipboard notification card" width="300"> | <img src="screenshots/clipboard-editor.png" alt="Clipboard editor window" width="230"> | <img src="screenshots/notification-history.png" alt="MD3 notification history window" width="230"> |

## Features

- **MD3 notification cards**: crisp high-DPI rendering (WPF + `SetProcessDPIAware`), supports `BottomRight` / `TopRight` / `TopCenter` positions; hover to pause dismissal, click to close.
- **Smooth multi-card stacking**: new notifications smoothly push existing cards up (`CubicEase EaseOut`), showing up to 5 cards at once, each with its own countdown.
- **Android-style clipboard editor**: click a clipboard card to open the minimal editor (`完成` (Done) / `Ctrl+Enter` writes back to the clipboard, `Esc` cancels); remembers window size and supports **Save as TXT**.
- **MD3 notification & clipboard history**: **left-click** (or right-click) the tray icon to open the **MD3-style** history window, with rounded filter tabs showing live counts, a thin rounded scrollbar, hover-highlighted cards, one-click copy (with a green "已复制" (Copied) pill), edit and clear; remembers window size (shared `editor_state.json` with the editor), and persists history in `notify_history.json` (last 200 entries by default, survives script restarts).
- **Gentle notification sounds**: includes the short, warm `pixel_warm_soft.wav`; works with any custom `.wav`, supports independent toggles and one-click tray mute.
- **KDE Connect enhancements (optional)** (Shizuku Edition recommended on Android):
  - Automatically captures [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) phone notifications from Windows Notification Center and shows them as MD3 cards;
  - Right-click any file and choose "Send to → 发送到手机 (Send to phone)" for a status card with an animated progress bar (including offline detection and persistent error messages).
- **Truly console-free background startup**: launched through `wscript.exe` + `run_hidden.vbs`, avoiding the Windows 11 Terminal flash.
- **Custom MD3 tray & window icon**: bundled high-DPI multi-size `app_icon.ico`, giving the taskbar, tray, history window and clipboard editor a consistent, crisp icon.

## Requirements

- Windows 10 / 11 (uses built-in **PowerShell 5.1 + WPF**, no extra runtime required)
- *Optional*: for phone notification forwarding, cross-device clipboard sync and right-click file sending, install [KDE Connect for desktop](https://github.com/KDE/kdeconnect-kde) and the phone-side **[KDE Connect (Shizuku Edition)](https://github.com/fantasy467/kdeconnect-android-shizuku)** (recommended; supports background clipboard sync on Android 10+), then pair them (and make sure Windows Notification Center allows [KDE Connect](https://github.com/KDE/kdeconnect-kde) notifications).

## Installation

### Option 1: Installer (Recommended)

Download the latest `MD3Notify-Setup-vX.Y.exe` from [Releases](https://github.com/fantasy467/md3-notify-windows/releases) and double-click to install:
- Installs to `%LOCALAPPDATA%\MD3Notify` by default (**no administrator rights required**).
- In-place upgrades stop the old process first and preserve your `md3_config.json`, `notify_history.json` and `editor_state.json`.
- Adds the startup entry and right-click "Send to phone" automatically, then starts silently in the background after installation.
- Can be uninstalled directly from Windows **Settings → Apps**.

### Option 2: Portable ZIP (Script Edition)

1. Extract the project to any permanent directory (e.g. `D:\MD3Notify`).
2. **Double-click `一键安装.bat`** (One-click install): it creates the configuration file, detects a paired [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) phone, adds startup and the right-click "Send to phone" entry, and starts silently right away.

> It's fine if your phone is offline or [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) isn't installed yet during setup — the first time you use "Send to → 发送到手机 (Send to phone)", the script will **automatically detect online devices** and remember them. If multiple phones are online (and no default device is fixed, or the previous device is offline), an **MD3 phone picker card** appears, with an option to "设为默认设备" (Set as default device).

## Configuration (`md3_config.json`)

The installer generates `md3_config.json` from `md3_config.example.json`. Every field includes a Chinese `_说明_` (description) comment, so you can edit it directly in Notepad. After editing, right-click the tray icon and choose **"重启脚本"** (Restart script) to apply changes (`send_to_phone.ps1` reads the config on every send).

| Parameter | Description | Default |
| --- | --- | --- |
| `CardPosition` | Notification position: `BottomRight` / `TopRight` / `TopCenter` | `"BottomRight"` |
| `TopOffsetPx` | Distance from the top edge of the screen in top positions (px) | `42` |
| `EdgeOffsetPx` | Offset from the right/bottom screen edge (px, reserved for shadow) | `6` |
| `ClipDisplayMs` | Clipboard card display duration (ms) | `1500` |
| `NotifDisplayMs` | Phone notification card display duration (ms) | `3000` |
| `SendSuccessMs` | Green success card duration after right-click file send (ms) | `2600` |
| `CornerRadius` | Card corner radius (px) | `20` |
| `NotifSoundEnabled` | Play a sound for phone notifications | `true` |
| `ClipSoundEnabled` | Play a sound for clipboard updates (off by default to avoid noise) | `false` |
| `NotifSoundFile` | Custom `.wav` filename (relative to project folder) or full path; leave empty for the system default | `"pixel_warm_soft.wav"` |
| `DeviceId` | [KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) device ID (optional) | `""` |
| `DeviceLabel` | Phone name shown in the send popup | `"My Phone"` |

## Uninstall

Run in the project directory:

```powershell
powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
```

Then right-click the system tray icon and exit.

## FAQ

- **KDE Connect doesn't receive Google / Gemini notifications?**
  [KDE Connect for Android](https://github.com/fantasy467/kdeconnect-android-shizuku) blacklists `com.google.android.googlequicksearchbox` by default, so it won't pass through even with "All" selected. In the phone's **[KDE Connect](https://github.com/fantasy467/kdeconnect-android-shizuku) → Notification sync settings**, search for `Google`, then uncheck and recheck it once to write it into the local whitelist.
- **Why is there no real byte-percentage when sending files via right-click?**
  `kdeconnect-cli --share` hands the task off to the background daemon and returns immediately without printing real-time transfer percentages. For byte-level progress of large files, check the notification shade on your phone.

## License

MIT