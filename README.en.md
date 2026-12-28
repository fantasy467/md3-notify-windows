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
| **Phone notification popups / two-way file transfer / shared clipboard** (`KDE Connect`) | Pushes phone notifications to PC popups (**click a card to open or bring up mirroring**); **two-way PC ⇄ phone file transfer** (an everyday LocalSend replacement); cross-device clipboard sharing | **Bundled in Full as a temporary official offline installer** (installed by default during setup, can be unchecked; install the [official Windows KDE Connect](https://github.com/KDE/kdeconnect-kde) separately for Slim). **The KDE protocol is being rewritten in Rust and built directly into MD3 Notify; once complete, the PC-side KDE Connect app is no longer needed and nearly all of that ~600 MB disk footprint can be saved** | Install **KDE Connect** (the [Shizuku build](https://github.com/fantasy467/kdeconnect-android-shizuku) is recommended; supports background clipboard sync on Android 10+) |
| **Stream PC games / desktop to your phone** (`Sunshine`) | An open-source game streaming server that runs on the PC. **MD3 Notify does not include it**; it only puts **start / stop / restart Sunshine service** actions in the tray menu so you don't have to dig through Windows services every time | **Not bundled**; install **Sunshine** only if you stream | Install **Moonlight** on the phone when streaming (ignore this if you don't stream) |

---

## Download and install (Full vs Slim)

Go to [Releases](https://github.com/fantasy467/md3-notify-windows/releases) to download the latest installer (current: **`v2.7.9`**).

| Edition | Installer | Who is it for? |
| --- | --- | --- |
| **Full (recommended for beginners)** | `MD3Notify-Rust-Full-Setup-v2.7.9.exe` | Bundles the latest official **scrcpy v5.2** + **Syncthing v2.2.0**, plus the official **KDE Connect** offline installer (optional during setup; currently ~600 MB on disk, which can be saved once the built-in Rust KDE protocol is ready); mirroring, folder sync, phone notifications and file transfer work out of the box |
| **Slim** | `MD3Notify-Rust-Slim-Setup-v2.7.9.exe` | No third-party tools bundled; for users who only need notifications / clipboard / TXT / shutdown, or already have scrcpy / Syncthing / KDE Connect installed |

* **The KDE protocol is being rewritten in Rust and built in**: once complete, the PC side no longer needs the official KDE Connect desktop app (~600 MB on disk), so nearly all of that disk footprint can be saved; the phone still uses the KDE Connect app. Current Full builds still bundle the official offline installer as a transition (about 600 MB is disk usage; only 3 small background processes, with low memory use).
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
  * See an important message while at the PC, click the notification and reply directly with your keyboard and mouse.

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
  * When submission completes, **the same card changes in place to a green success or red error message** (the exact transfer percentage is visible in the phone's notification shade).
* **Phone → PC**: in the phone gallery, file manager or any app, tap **Share → KDE Connect → send to PC**, and the file arrives on the PC just as quickly.
* The settings page detects paired online devices automatically and supports the Microsoft Store version of KDE Connect.
* The PC-side KDE protocol is being rewritten in Rust and built into MD3 Notify; once complete, the ~600 MB official KDE Connect desktop app is no longer needed (the phone still uses the KDE Connect app).

### 4. Two-way Syncthing folder sync (custom directories, no SyncTrayzor)

* **Built-in Syncthing management page** talks directly to the local REST API (reads the API Key from `config.xml` automatically, no browser needed), fully replacing the old, bloated SyncTrayzor wrapper.
* **Custom folders and paths**: add as many folders as you like, each with **a freely chosen name and local PC save path** (for example, sync **Phone Screenshots** to `E:\Screenshots` and **Phone Screen Recordings** to a folder on another drive); supports one-click rescan, pause/resume, edit, remove (removes from the configuration only, **never deletes files from disk**) and one-click acceptance of share requests from the phone.
* **Two-way sync and fast default preset**: new or accepted folders use the **Fast two-way sync** preset by default (send & receive, `Fs Watcher Delay = 1s`, no versioning) — additions, edits and deletions on either side sync within seconds:
  * **Deleting files while offline or shut down is fine**: after reconnecting, earlier deletion markers are recognized and synced, so deleted files are **not** pulled back;
  * **If you want “delete on PC → delete on phone, delete on phone → keep on PC”**: keep **Send & Receive** on both sides and simply enable **`Ignore Delete`** in **advanced settings on the PC side**.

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

* **Mirroring & display**: `Mirroring` / `Video & audio` / `Window & control`
* **Notifications & system**: `Notification cards` (centralized source toggles, duration, 24 sounds, font size and 13 themes) / `System & appearance` (watched folders, notification takeover, clipboard & TXT file association, system font)
* **Extension services**: `KDE Connect` / `Syncthing`
* **About & support**: `About` (version, MIT license, project home, open-source references and third-party notices) / `Support`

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
