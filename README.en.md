# MD3 Notify

English | [简体中文](README.md) | [License](LICENSE)

**Windows desktop notifications, clipboard editing, TXT viewing, screenshot alerts, phone screen mirroring, two-way file transfer, automatic folder sync, streaming service controls and a shutdown timer — all tucked into one good-looking, lightweight tray app.**

If you use a **Windows PC + Android phone**, MD3 Notify connects the whole cross-device workflow: **see phone notifications on your PC and click a card to open phone mirroring and reply; send files without opening LocalSend; sync folders without the bloated, fragile SyncTrayzor.**

**MD3 Notify (2.x)** is built with pure native **Rust + Slint** — **no browser engine (no WebView2 / Electron / Tauri / Qt), a single exe of about 23 MB, zero console windows, fast startup and a light idle footprint (target 10–35 MB RAM)**.

---

## Getting started: what does each feature do, and what do I need on the PC and phone?

> **All phone-related features are optional add-ons** — if you only want prettier notifications, clipboard editing, TXT editing and a shutdown timer, you don't need to install anything else.

| What you want | What is the tool for? | Bundled with the PC installer? | What do you need on the phone? |
| --- | --- | --- | --- |
| **Prettier notifications / clipboard / TXT / folder monitoring notifications / shutdown timer** | Built into **MD3 Notify itself**; works right after installation | **Bundled** (both Full and Slim) | **Nothing** |
| **Mirror and control your phone on the PC** (`scrcpy`) | Mirrors your phone screen to the PC with low latency so you can control the phone with a mouse and keyboard (supports **turning the phone screen off while mirroring and back on when mirroring stops**) | **Bundled in Full** (install separately for Slim) | **No app required**; just enable USB debugging / wireless debugging in **Developer options** on the phone |
| **Two-way folder sync between PC and phone** (`Syncthing`) | Automatically syncs custom folders both ways (for example, phone screenshots are sent automatically to a drive and folder you choose on the PC). *Note: **SyncTrayzor** was just an old wrapper around Syncthing — bloated and fragile. **MD3 Notify manages it directly, so you no longer need SyncTrayzor*** | **Bundled in Full** (install separately for Slim) | Install **Syncthing** (Syncthing-Fork is recommended on Android) and pair once by scanning the code |
| **Phone notification popups / two-way file transfer / shared clipboard / remote commands from phone** (`KDE Connect`) | Pushes phone notifications to PC popups (**click a card to open or bring up mirroring**); **two-way PC ⇄ phone file transfer** (an everyday LocalSend replacement); cross-device clipboard sharing; once RunCommand is enabled, phone KDE Connect's Run Command plugin can trigger predefined PC commands (off by default) | **Built-in Rust KDE Connect (enable in Settings, experimental)** — no official desktop app required; installing the [official Windows KDE Connect](https://github.com/KDE/kdeconnect-kde) separately is still supported as a fallback | Install **KDE Connect** (the [Shizuku build](https://github.com/fantasy467/kdeconnect-android-shizuku) is recommended; supports background clipboard sync on Android 10+) |
| **Stream PC games / desktop to your phone** (`Sunshine`) | An open-source game streaming server that runs on the PC. **MD3 Notify does not include it**; it only puts **start / stop / restart Sunshine service** actions in the tray menu so you don't have to dig through Windows services every time | **Not bundled**; install **Sunshine** only if you stream | Install **Moonlight** on the phone when streaming (ignore this if you don't stream) |

---

## What does it save? One MD3 Notify replaces three desktop apps

The traditional setup means installing **official KDE Connect desktop + SyncTrayzor (Syncthing wrapper) + scrcpy** separately, plus MD3 Notify: four apps, three tray/auto-start apps and a pile of background processes. Starting with 2.10.0, the Full installer takes over all of them:

| Item | Traditional separate setup | MD3 Notify 2.15.0 Full | Saved |
| --- | --- | --- | --- |
| Download / installer size | KDE Connect 97.9 MB + SyncTrayzor 92.6 MB + scrcpy 11.6 MB + MD3 Notify Slim 10.6 MB ≈ 212.7 MB | Single Full installer **30.05 MB** | **~182 MB download** |
| Actual disk usage | KDE Connect unpacked ~566 MB + SyncTrayzor extracted ~227 MB + scrcpy 26 MB + MD3 Notify 24 MB ≈ 843 MB | MD3 Notify 24 MB + bundled syncthing.exe 35 MB + scrcpy 26 MB ≈ 86 MB (built-in KDE adds no files) | **~750 MB disk** |
| Auto-start / tray apps | Official KDE Connect + SyncTrayzor + MD3 Notify = 3 | Only MD3 Notify = 1 | **2 fewer auto-start apps and 2 fewer tray icons** |
| Background processes | Official KDE Connect 3 processes (kdeconnectd / kdeconnect-indicator / dbus-daemon) + SyncTrayzor and its runtime + MD3 Notify | Built-in KDE runs inside the MD3 Notify process — **0 extra KDE processes**; Syncthing is launched on demand as a single syncthing.exe | **3 fewer KDE background processes and no SyncTrayzor at all** |

- **KDE Connect desktop rewritten in Rust**: protocol, pairing, TLS, notifications, clipboard and file transfer are all native. No 97.9 MB official offline installer and no ~566 MB Qt / KDE / DBus desktop stack; just flip one switch in Settings, with 0 extra processes and 0 extra auto-start entries.
- **Built-in Syncthing management**: no SyncTrayzor (92.6 MB portable package, ~227 MB extracted). Only the required `syncthing.exe` (35 MB) is bundled inside the 30 MB Full installer and managed directly over the Syncthing REST API — saving 92.6 MB download, ~190 MB disk and one tray auto-start app.
- **scrcpy + Syncthing + built-in KDE in one Full installer**: no separate downloads, extraction or path setup; scrcpy and Syncthing only run when used, and the Slim installer is just **10.6 MB**.
- **No browser engine or heavy shell**: pure Rust + Slint — no WebView2 / Electron / Tauri / Qt / .NET; main exe ~24 MB, no admin rights, upgrades keep your config.
- **Small extras included**: a TXT viewer/editor that can be set as the Windows default, clipboard editor and shutdown timer capsule are all built in; Sunshine is started on demand only — never resident or auto-started.

---

## Download and install (Full vs Slim)

Go to [Releases](https://github.com/fantasy467/md3-notify-windows/releases) to download the latest installer (current: **`v2.15.0`**).

| Edition | Installer | Who is it for? |
| --- | --- | --- |
| **Full (recommended for beginners)** | `MD3Notify-Rust-Full-Setup-v2.15.0.exe` | Bundles the latest official **scrcpy v5.2** + **Syncthing v2.2.0**; mirroring and folder sync work out of the box, while phone notifications / clipboard / file transfer use the built-in Rust KDE Connect enabled in Settings (no official desktop app required) |
| **Slim** | `MD3Notify-Rust-Slim-Setup-v2.15.0.exe` | No third-party tools bundled; for users who only need notifications / clipboard / TXT / shutdown, or already have scrcpy / Syncthing / KDE Connect installed |

* **No administrator rights needed**: installs to `%LOCALAPPDATA%\MD3Notify` by default and adds Explorer's right-click **Send to → Send to phone** entry.
* **Painless upgrades and switching**: both editions share the same directory; overwriting or switching editions automatically closes the old process and **fully preserves configuration and history** (switching from Full to Slim automatically removes the bundled third-party tools).
* **Requirements**: Windows 10 (1809+) / Windows 11 (64-bit); each Release includes `SHA256SUMS.txt`.
* **Upgrading from 1.x (PowerShell edition)**: quit and uninstall the old 1.x first, then install 2.x to avoid two tray icons (the old configuration and history are compatible and read directly).

---

## Highlights and usage scenarios

### 1. Phone notifications → click a card to open mirroring instantly (no phone interaction needed)

* **After pairing KDE Connect**, incoming phone messages are pushed to the PC automatically as rounded MD3E cards (soft theme-colored background, up to 12 lines / 1200 characters, so long messages stay readable).
* **Clicking a phone notification card connects the whole flow**:
  * If **mirroring is not running yet** → **automatically launches `scrcpy` and opens phone mirroring**;
  * If **mirroring is already running (even hidden in the background)** → **brings the mirroring window back and pins it to the top**!
  * See an important message while at the PC, click the notification and reply directly with your keyboard and mouse; the card also shows the phone notification's own **action buttons** (up to two) and a **Reply** button that opens a quick reply window (Ctrl+Enter to send).
* **Notification cancel & phone shares**: clearing a notification on the phone withdraws its card on the PC; text or links shared from the phone pop up as cards — click text to copy, click a link to open it in the default browser.

### 2. One-click mirroring control from the bottom-right tray (tri-color icon + full scrcpy settings)

* **One-click toggle and instant show/hide**:
  * Left-click the bottom-right tray icon → **start mirroring**;
  * Click again while mirroring is visible (or press **`Alt + .`**) → **hide the mirroring window in the background without disconnecting**;
  * Click once more → **instantly back to the foreground**, handy for quick replies.
* **Tri-state colored icon, status at a glance**:
  * **Blue**: mirroring is off
  * **Yellow**: mirroring is running and the window is visible
  * **Red**: mirroring stays connected in the background with the window hidden
* **Complete visual `scrcpy` settings built in** (no command line required):
  * Supports **turning the phone screen off while mirroring and lighting it again only when mirroring stops**, stay awake / keep screen on, bitrate and constant bitrate CBR, encoder, max size, frame rate, render driver, audio toggle, clipboard auto-sync toggle, keyboard/mouse and input method, and more.
* **Multiple phones and accurate position memory**: mirror several phones at the same time without replacing each other; right-click to choose a USB/wireless device or enable **auto-mirror on connect**; remembers each phone's window position using client-area coordinates (`v2.6.1` fixed upward drift and title-bar overlap after repeated toggles).

### 3. Two-way PC ⇄ phone file transfer (an everyday LocalSend replacement)

* **PC → phone**: no need to open LocalSend and wait for device discovery! Right-click any file in Explorer → **Send to → Send to phone**:
  * **A persistent MD3E morphing loading card appears instantly at 0ms** (showing file name and size); submission runs silently and asynchronously in the background, with zero console windows and no spinning cursor;
  * While sending, the card title updates in place with a live percentage (about every 2 seconds); on completion **the same card changes in place to a green success or red error message**.
* **Phone → PC**: in the phone gallery, file manager or any app, tap **Share → KDE Connect → send to PC**, and the file arrives on the PC just as quickly.
* The built-in KDE page supports **accepting/rejecting pairing requests, paired-device management (send target, unpair), manual IP probe, device name, receive folder, restart, log and receive-folder shortcuts**, plus **remote commands from phone (RunCommand)**: off by default; enable it and edit the whitelist as `name=command` lines (21 presets included: Lock screen, shut down now / in 10, 30 or 60 minutes, cancel shutdown, restart, sign out, sleep, plus Notepad, Calculator, Explorer, Paint, Task Manager, Control Panel, Windows Settings, Downloads/Desktop folders, screen snip, PowerShell and Command Prompt), then the phone's Run Command plugin can fetch the list and receive live output — only commands in the list are executed; the external Microsoft Store KDE Connect fallback (`kdeconnect-cli`) stays collapsed under Advanced/fallback.

### 4. Two-way Syncthing folder sync (custom directories, no SyncTrayzor)

* **Built-in Syncthing management page** talks directly to the local REST API (reads the API Key from `config.xml` automatically, no browser needed), fully replacing the old, bloated SyncTrayzor wrapper; the local Device ID has a **QR code** button so the Syncthing app can scan it to add the PC.
* **Custom folders and paths**: add as many folders as you like, each with **a freely chosen name and local PC save path** (for example, sync **Phone Screenshots** to `E:\Screenshots` and **Phone Screen Recordings** to a folder on another drive); supports one-click rescan, pause/resume, edit, remove (removes from the configuration only, **never deletes files from disk**) and one-click acceptance of share requests from the phone.
* **Two-way sync and fast default preset**: new or accepted folders use the **Fast two-way sync** preset by default (send & receive, `Fs Watcher Delay = 1s`, no versioning) — additions, edits and deletions on either side sync within seconds:
  * **Deleting files while offline or shut down is fine**: after reconnecting, earlier deletion markers are recognized and synced, so deleted files are **not** pulled back;
  * **If you want “delete on PC → delete on phone, delete on phone → keep on PC”**: keep **Send & Receive** on both sides and turn on **Ignore Delete (ignoreDelete)** while editing the folder on the PC (the fast preset turns it off).

### 5. Themed MD3E notifications, clipboard / TXT editing and desktop widgets

* **13 lighter MD3E preset themes** (default Cloud Sea Blue, minimal black & white, and more) + automatic light/dark switching; **normal notification cards use the theme-colored background** (success/error stay green/red), with no borders, no dividers and very light shadows.
* **Smooth high-refresh stacking and click-through**: 8 persistent slots in a single window, 8ms explicit damping animation (ready for 120Hz displays), hover pauses dismissal, transparent empty areas click through across processes without blocking apps underneath, and the window stays out of the taskbar without stealing focus.
* **24 original notification sounds + independent source management**: phone, Telegram, AyuGram, SyncTrayzor, clipboard, folder monitoring, file transfer and other apps can each be **toggled independently with their own duration in seconds and sound** (selecting a sound plays a preview automatically); same-status cards update in place without flooding, and history supports search and one-click copy.
* **Clipboard editor and default TXT editor**: click the card after copying text to edit multiple lines (`Ctrl + Enter` writes back, long text scrolls, save as `.txt`); can also register as the **Windows default `.txt` viewer/editor** (supports UTF-8/16/ANSI).
* **Screenshot / folder monitoring alerts**: automatically filters temporary browser downloads and temporary files such as PixPin's `foo.png.random-suffix` files (no duplicate popups); when a new file arrives, click the card to select it directly in Explorer.
* **Sunshine service controls and shutdown timer capsule**: one-click start/stop/restart of `SunshineService` from the tray (elevates only for service operations); the shutdown timer shows a draggable monospaced countdown capsule (turns red for the final 60 seconds), and exiting cleans up any leftover shutdown schedule.
* **Follow the system UI font (noMeiryoUI compatible)**: off by default; when enabled, it takes effect after a restart.

---

## Settings layout (4 groups · 9 pages in the left navigation)

Click **Settings...** in the tray to configure everything graphically (drag the window edges to resize, with the size remembered; click **Apply** to take effect immediately):

**No manual needed for first-time use**: the Mirroring, Syncthing and KDE Connect pages each start with a numbered “First time?” guide card — click the header to collapse it, and the collapsed state is saved so it stays tucked away next time (click “Expand” to show the steps again); the KDE page includes pending-pairing accept/reject, paired-device management (set send target, unpair), manual IP probe, device name, receive folder and log shortcuts. The external `kdeconnect-cli` settings are tucked into a collapsed Advanced/fallback section.

* **Mirroring & display**: `Mirroring` / `Video & audio` / `Window & control`
* **Notifications & system**: `Notification cards` (centralized source toggles, duration, 24 sounds, font size and 13 themes) / `System & appearance` (watched folders, notification takeover, clipboard & TXT file association, system font)
* **Extension services**: `KDE Connect` / `Syncthing`
* **About & support**: `About` (version, update check, GitHub Releases link, MIT license, project home, open-source references and third-party notices) / `Support`

---

## FAQ

**1. Will uninstalling the old SyncTrayzor lose my pairing and synced folders?** As long as you **do not check the option to delete the Syncthing config/data directory** when uninstalling, and then use MD3 Notify Full (or point it at a standalone `syncthing.exe`), your existing pairings and folders are kept seamlessly and can be managed directly from the settings page.

**2. Should I choose Full or Slim?** Choose **Full** if you want mirroring and folder sync to work right after installation; choose **Slim** if you already installed scrcpy / Syncthing yourself, or only use notifications, clipboard, TXT editing and the shutdown timer.

**3. KDE Connect doesn't receive Google / Gemini notifications?** The Android KDE Connect app puts `com.google.android.googlequicksearchbox` on its blacklist by default. On the phone, open **KDE Connect → Notification sync settings**, search for `Google`, and manually **uncheck it, then check it again** once to allow it through.

**4. Why don't notification cards appear in the taskbar or in `Alt + Tab`?** They are intentionally focusless overlays so they never steal focus while you type or play games; transparent empty areas also click through to the window underneath automatically.

---

## Developers and build

<details> <summary>Expand for the tech stack, module layout, data directory and build commands</summary>

* **Architecture**: pure native Rust + Slint 1.19.1 + `windows-rs` (no PowerShell / WPF / WebView2 / Electron / Tauri / Qt); a single binary of about 23.3 MB (`fat LTO` + Skia antialiased renderer), with 17 official Material Symbols Rounded vector paths built in.
* **Core modules**: `clipboard_watch`, `notif_watch`, `folder_watch`, `scrcpy`, `send_to_phone`, `syncthing`, `syncthing_api`, `sunshine`, `shutdown`, `system_font`, `theme`, `theme_presets`, `spring`, `settings_spring`, `loading_shapes`, `runtime_env`.
* **Data directory**: `%LOCALAPPDATA%\MD3Notify` by default (`md3_config.json`, `notify_history.json`, `system_font.log`, `startup_env.log`, `pixel_warm_soft.wav`).
* **Build**: `cargo build --release` (defaults to `winit + Skia` rendering with Per-Monitor DPI v2 awareness; optional OpenGL renderer: `cargo build --release --locked --no-default-features --features renderer-femtovg`, or software renderer: `cargo build --release --locked --no-default-features --features renderer-software`).
* **CI**: `build-rust.yml` builds on push; `release-installer.yml` runs on `v*` tags, automatically fetches the latest official scrcpy and Syncthing, builds both installers, runs a silent-install smoke test and generates `SHA256SUMS.txt`.
* **Uninstall**: uninstall `MD3 Notify (Rust)` from Windows **Settings → Apps** (user configuration and history are kept by default).

</details>

## License

MIT License. The bundled scrcpy and Syncthing in the Full edition follow their respective open-source licenses; full third-party component notices are available in `THIRD_PARTY_NOTICES.md` and in the license files under `licenses/` and `scrcpy/` in the install directory.
