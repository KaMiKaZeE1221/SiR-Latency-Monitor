# SiR Latency Monitor

A small, fast Windows monitor for network latency. SiR Latency Monitor probes your gateway, LAN devices and internet endpoints on a fixed interval and shows live latency, jitter and packet loss in one compact window, with a real-time chart, optional CSV/JSONL logging and an optional read-only web dashboard for your phone or another computer.

SiR Latency Monitor is written in Rust with a native UI (egui on Direct3D 11, with OpenGL as a fallback). There is no browser engine or WebView2 inside: it is a single ~11 MB executable that uses a few percent of one CPU core while the window is open and almost nothing when minimized.

![SiR Latency Monitor overview: live latency chart and target cards](docs/overview.png)

## Screenshots

| Targets | Logging |
| --- | --- |
| ![Targets page with the detected network and the target list](docs/targets.png) | ![Logging page with CSV/JSONL output settings](docs/logging.png) |

### Settings

| Monitoring | Alerts |
| --- | --- |
| ![Settings, Monitoring: probing and graphing](docs/settings-monitoring.png) | ![Settings, Alerts: alert rules](docs/settings-alerts.png) |

| Appearance | Window |
| --- | --- |
| ![Settings, Appearance: theme, custom colours and flat look](docs/settings-appearance.png) | ![Settings, Window: startup, tray and session](docs/settings-window.png) |

| Web access | About |
| --- | --- |
| ![Settings, Web access: read-only dashboard for your network](docs/settings-web-access.png) | ![Settings, About: version and updates](docs/settings-about.png) |

## Download

Get the latest installer from the [Releases page](https://github.com/KaMiKaZeE1221/SiR-Latency-Monitor/releases/latest) (`SiR-Latency-Monitor-Setup-<version>.exe`).

- Per-user install to `%LOCALAPPDATA%\SiR Latency Monitor`, no administrator prompt.
- Start menu and desktop shortcuts are optional.
- Updates install from inside the app (Settings › About › Updates).
- The installer is not code-signed, so SmartScreen may say "Windows protected your PC" the first time. Choose **More info › Run anyway**.

Uninstall from **Settings › Apps › Installed apps › SiR Latency Monitor**. Your settings and log files in `%APPDATA%\SiR Latency Monitor` are kept.

Upgrading from NetPulse: run the new installer (or use **Install and restart** in NetPulse 1.3.x). It closes NetPulse, removes it, and carries over your settings and launch-at-sign-in choice.

## Features

- **Live target cards** with latency, a quality rating, a sparkline, average, jitter and packet loss. Drag a card to reorder your targets.
- **Real-time chart** with per-target legend toggles, loss markers, a hover readout and 1m / 5m / 15m / 1h windows. It can be turned off entirely for the lowest CPU use.
- **Smooth graphs** (optional) sample every second and bridge short gaps so lines stay continuous; with it off, graphs step once per probe result.
- **LAN and WAN targets** in one list. Probe with ICMP or TCP connect time, where a refused connection still counts as a round trip.
- **Sub-millisecond ICMP and TCP**: round trips are timed in microseconds, so fast LAN links show values like `0.42 ms`. **High-resolution timing** keeps the fastest of three quick samples.
- **Automatic gateway detection** from the Windows routing table, ignoring VPN and virtual adapters.
- **Alerts** for high latency and consecutive losses, as Windows notifications.
- **Optional file logging** to CSV or JSONL, all probes or failures only, one file per day. **Export session** writes the in-memory history to CSV.
- **Optional web dashboard**: a read-only page for other devices. Off by default, LAN-only by default, protected by a private access key; WAN exposure needs an explicit confirmation.
- **Dark and light themes** plus a custom palette (accent, background, surface, text, muted, success, warning, danger). A custom palette applies to the theme it suits, so the theme switch always moves between a dark and a light look.
- **Flat look** turns off every glow and shadow for a plain, flat style, in the app and on the web dashboard.
- **Window options**: launch at sign-in, start minimized, minimize to tray, always on top, collapsible sidebar, remembered size and position.
- **Built-in updater** that checks GitHub releases, verifies the installer's SHA-512 and installs it.

## Using SiR Latency Monitor

| View | What it does |
| --- | --- |
| **Overview** | Summary tiles (WAN latency, loss, jitter, targets online), the latency chart and live target cards. Drag a card to change the order. |
| **Targets** | The target table and the detected network. Add, edit, enable or disable and remove targets. |
| **Logging** | File logging on or off, format, mode and folder, rows written, and session export. |
| **Settings** | Monitoring, Alerts, Appearance, Window, Web access and About (with Updates). |

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+N` | New target |
| `Ctrl+1` to `Ctrl+4` | Overview, Targets, Logging, Settings |
| `Ctrl+B` | Collapse or expand the sidebar |
| `Esc` | Close the open dialog |

### Updates

Settings › About › Updates checks the newest GitHub release for `latest.yml`, which names the installer, its size and its SHA-512. If a newer version exists you can download it, SiR Latency Monitor checks the hash, and **Install and restart** closes SiR Latency Monitor and runs the installer. With **Check for updates on startup** on (the default), SiR Latency Monitor checks once each time it starts and shows a notice when an update is ready. Nothing is installed without you.

The update check is the only request SiR Latency Monitor makes besides your own probes. It sends no information about you or your targets.

### Web dashboard

Settings › Web access starts a small read-only HTTP server (default port `8675`):

- **LAN only** by default: requests from public addresses are rejected by SiR Latency Monitor itself, even if a router forwards the port. **Any network** needs a confirmation and shows a warning.
- Every link carries a private access key (`?token=…`). **New access key** replaces it and invalidates old links.
- The page shows the same tiles, chart and target cards, follows your theme, colours and flat look setting, and refreshes at your probe interval. Nothing on it can change settings, targets or logs.

## Where things live

| Data | Location |
| --- | --- |
| Settings and window state | `%APPDATA%\SiR Latency Monitor\` |
| Logs | `%APPDATA%\SiR Latency Monitor\logs\` unless you choose another folder |
| Installed app | `%LOCALAPPDATA%\SiR Latency Monitor\` |

SiR Latency Monitor was called **NetPulse** up to version 1.3.1. On first launch it copies your settings from `%APPDATA%\NetPulse` (used by NetPulse 1.2.x and 1.3.x, including the Electron version), so targets and preferences carry over. Installing 1.4.0 or later over NetPulse replaces it: the old app, shortcuts and launch-at-sign-in entry are removed and nothing is installed twice.

## Building from source

Requirements: Windows 10 or 11 (x64), the Rust toolchain (1.95 or newer), and NSIS 3 for the installer.

```powershell
cd native
cargo run            # debug build
cargo build --release
```

Set `NETPULSE_USER_DATA` to a folder to run with separate settings (useful for testing; it also skips the single-instance lock).

### Installer and releases

```powershell
.\scripts\build-native-installer.ps1   # release build, dist-installer\SiR-Latency-Monitor-Setup-<version>.exe and latest.yml
.\scripts\publish-release.ps1          # build, then publish a GitHub release with both files (needs gh)
```

`publish-release.ps1` tags the release `V<version>_Release`, uses this version's section of [CHANGELOG.md](CHANGELOG.md) as the notes, and uploads the installer and `latest.yml`. Every release must include `latest.yml`, because that is what the in-app updater reads. Bump `version` in `native/Cargo.toml` and add a CHANGELOG entry before publishing.

`makensis.exe` is found on `PATH`, in Program Files, or in the copy Tauri caches under `%LOCALAPPDATA%\tauri\NSIS-3.13`.

## Project layout

```
native/
  Cargo.toml
  build.rs              Embeds the icon and version info
  assets/               icon.ico, icon.png, web-dashboard.html
  src/
    main.rs             Startup, single instance, window and runtime
    core.rs             Probe scheduling, history, stats, alerts, settings I/O
    probe.rs            ICMP and TCP probes
    logger.rs           Batched CSV/JSONL logger with daily files
    settings_model.rs   Defaults, validation and migration of settings.json
    systeminfo.rs       Gateway and local address detection
    web.rs, web_history.rs   Read-only web dashboard server
    palette.rs          Palette derivation shared with the web dashboard
    platform.rs         Windows integration: tray, notifications, sign-in item
    updater.rs          GitHub release check, download and SHA-512 check
    ui/                 The egui interface: views, settings, chart, theme, widgets
installer/sir-latency-monitor.nsi  NSIS installer script
scripts/                Build and release scripts
```

## How probing works

- **ICMP** sends an echo request through the Windows ICMP API (no `ping.exe` window or process) and times the reply with the high-resolution clock. `ping.exe` only reports whole milliseconds (`time<1ms`), so the app times the call itself. If the API is unavailable it falls back to `ping.exe`.
- **TCP** measures connect time to the target port. A refused connection still proves the host is reachable, so its time counts. High-resolution timing takes the fastest of three samples.
- Each target runs on its own loop with a small stagger, so one slow target never delays the others.
- History is kept in memory (about an hour per target at 1 s) and cleared on quit or session reset. Turn on logging to keep long-term data.

## Licence and legal

- SiR Latency Monitor is free software released under the [GNU General Public License version 3](LICENSE.txt). You may use, study, change and share it; if you distribute a modified version, it must also be released under GPLv3 with its source code.
- [Terms of Service](TERMS_OF_SERVICE.md) and [Privacy Policy](PRIVACY_POLICY.md) describe the official app, its web dashboard and its update channel. In short: no accounts, no telemetry, and the only outside request besides your probes is the optional GitHub update check.
- [Third-party notices](THIRD_PARTY_NOTICES.md) lists every open-source crate built into SiR Latency Monitor with its licence text. Regenerate it with `.\scripts\generate-third-party-notices.ps1` after changing dependencies.
- The installer shows the licence and installs these files next to `sir-latency-monitor.exe`.
