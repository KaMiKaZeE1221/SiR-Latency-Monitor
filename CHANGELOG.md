# Changelog

All notable changes to SiR Latency Monitor (called NetPulse up to 1.3.1) are listed here. Versions follow [Semantic Versioning](https://semver.org/).

## [1.6.0] - 2026-12-20

### Changed
- **Much less video memory.** The window is now drawn with Direct3D 11 instead of OpenGL. On an AMD Radeon RX 6800 XT the app went from about 97 MB of dedicated video memory to about 25 MB at the default window size, and from 123 MB to 42 MB maximized. Most of the old figure was the OpenGL driver itself, not the app. The look is unchanged: the new renderer draws the same way, and screenshots of both match to within 3/255 on a handful of pixels. It also uses a little less CPU.
- While the window is hidden in the tray, its frame buffers are released and nothing is drawn, which brings video memory down to about 12 MB until the window is opened again.
- If Direct3D 11 can't start, the app falls back to OpenGL automatically. Setting the environment variable `SIR_LATENCY_RENDERER=glow` forces OpenGL.

## [1.5.1] - 2026-12-20

### Fixed
- **Tray icon clicks.** A single left click on the tray icon no longer opens the menu as if it were a right click; it now does nothing. Double-click the icon to open the window. Right click still shows the menu.

## [1.5.0] - 2026-12-18

### Added
- **Reorder targets** by dragging a target card on the Overview to a new spot. The other cards make room as you drag, the page scrolls when you hold a card near the top or bottom edge, and the new order is saved and used by the graph legend, the Targets table and the web dashboard.

### Changed
- **ICMP now reads below 1 ms.** Probes use the Windows ICMP API and are timed with the high-resolution clock, instead of running `ping.exe`, which only reports whole milliseconds and showed every faster reply as 0.5 ms. Fast LAN targets now show real values such as 0.42 ms. If the API is unavailable the app falls back to `ping.exe`.
- ICMP no longer starts a `ping.exe` process for every probe, which lowers CPU use with many targets.
- **High-resolution timing** (Settings › Monitoring) now applies to ICMP as well as TCP: it keeps the fastest of three quick samples.

## [1.4.0] - 2026-12-17

NetPulse is now **SiR Latency Monitor**.

### Changed
- Renamed the app, installer, window, tray menu, notifications and web dashboard to SiR Latency Monitor. The GitHub repository moved to [KaMiKaZeE1221/SiR-Latency-Monitor](https://github.com/KaMiKaZeE1221/SiR-Latency-Monitor); links to the old repository redirect.
- The app installs to `%LOCALAPPDATA%\SiR Latency Monitor` as `sir-latency-monitor.exe`, and keeps its settings in `%APPDATA%\SiR Latency Monitor`.
- Daily log files are named `sir-latency-monitor-<date>.csv` (or `.jsonl`), and session exports `sir-latency-session-<date>.csv`.

### Upgrading from NetPulse
- Installing over NetPulse (or choosing **Install and restart** in NetPulse 1.3.x) closes NetPulse and removes it, including its shortcuts and uninstall entry, so the app is not installed twice.
- Settings, targets, colours and window position are copied from `%APPDATA%\NetPulse` on the first launch. The old folder is kept as a backup.
- If NetPulse started at sign-in, SiR Latency Monitor does too.

## [1.3.1] - 2026-12-17

### Added
- **Flat look** (Settings › Appearance › Layout) turns off the glows and shadows on cards, icons, buttons, status dots, graph lines and the page background for a plain, flat style. The web dashboard follows the same setting.

## [1.3.0] - 2026-12-17

The first release of the native Rust NetPulse. It replaces the Electron app with the same look and features in a single small executable.

### Changed
- Rewrote NetPulse in Rust with a native UI (egui on OpenGL). There is no Electron or WebView2: the app is one ~11 MB executable and uses a few percent of one CPU core with the window open and under 1% when minimized.
- Every view (Overview, Targets, Logging, Settings) keeps the original layout, colours, animations, dialogs, toasts and keyboard shortcuts.
- The installer is now a small per-user NSIS installer (under 5 MB) that installs to `%LOCALAPPDATA%\NetPulse` with optional Start menu and desktop shortcuts. Uninstalling removes the launch-at-sign-in entry and keeps your settings and logs.
- A custom colour palette now applies only to the theme it suits (a dark palette in dark mode, a light palette in light mode), so switching to the light theme always gives a light look.
- Animations slow down while the window is in the background to save CPU.

### Added
- Built-in updater in Settings › About › Updates. It checks the newest GitHub release for `latest.yml`, downloads the installer, verifies its SHA-512 and installs it. An optional check runs on startup (on by default).
- NetPulse is now licensed under the GNU General Public License version 3, with a Terms of Service, a Privacy Policy and third-party licence notices. The installer shows the licence and installs these files.

### Fixed
- Turning **Smooth graphs** off now also stops the smooth scrolling in the main window; graphs step once per probe result, matching the web dashboard.
- Panel shadows no longer show through the translucent panels in the light theme.

### Compatibility
- Settings in `%APPDATA%\NetPulse` from the Electron version (1.2.x) are read as-is, so targets, colours, logging and window preferences carry over.

## [1.2.6]

The last Electron release.
