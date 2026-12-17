#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! SiR Latency Monitor (formerly NetPulse): a native (egui) port of the Electron latency monitor.

mod core;
mod logger;
mod model;
mod palette;
mod platform;
mod probe;
mod settings_model;
mod systeminfo;
mod ui;
mod updater;
mod web;
mod web_history;

use eframe::egui;
use platform::InstanceGuard;

fn window_icon() -> Option<egui::IconData> {
    // Use the largest PNG frame inside the bundled .ico for the title bar and taskbar.
    let bytes: &[u8] = include_bytes!("../assets/icon.ico");
    if bytes.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let png = (0..count)
        .filter_map(|index| {
            let entry = 6 + index * 16;
            let size = u32::from_le_bytes(bytes.get(entry + 8..entry + 12)?.try_into().ok()?) as usize;
            let offset = u32::from_le_bytes(bytes.get(entry + 12..entry + 16)?.try_into().ok()?) as usize;
            bytes.get(offset..offset + size)
        })
        .filter(|image| image.starts_with(b"\x89PNG"))
        .max_by_key(|image| image.len());
    match png {
        Some(png) => eframe::icon_data::from_png_bytes(png).ok(),
        None => eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok(),
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    if has("--sir-latency-quit") || has("--netpulse-quit") {
        platform::signal_existing_quit();
        return Ok(());
    }

    // Isolated test runs (SIR_LATENCY_USER_DATA) skip the single-instance lock.
    let instance = if core::isolated() {
        InstanceGuard::none()
    } else {
        match InstanceGuard::acquire() {
            Some(guard) => guard,
            None => {
                platform::signal_existing_show();
                return Ok(());
            }
        }
    };

    core::migrate_legacy_data();
    platform::register_app_id();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("sir-latency-worker")
        .enable_all()
        .build()
        .expect("tokio runtime");
    let core = core::Core::start(runtime.handle().clone());
    let settings = core.settings();
    let start_minimized = settings.start_minimized;
    let start_hidden = start_minimized && settings.minimize_to_tray;
    let saved = ui::read_window_state();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(core::APP_NAME)
        .with_app_id(platform::APP_USER_MODEL_ID)
        .with_decorations(false)
        .with_inner_size([saved.map(|s| s.width).unwrap_or(1440.0), saved.map(|s| s.height).unwrap_or(940.0)])
        .with_min_inner_size([1080.0, 700.0])
        .with_maximized(saved.map(|s| s.maximized).unwrap_or(false))
        .with_visible(!start_hidden);
    if let Some((x, y)) = saved.and_then(|s| Some((s.x?, s.y?))) {
        viewport = viewport.with_position([x, y]);
    }
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        centered: saved.and_then(|s| s.x).is_none(),
        ..Default::default()
    };
    let result = eframe::run_native(
        core::APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, core, instance, start_hidden, start_minimized && !start_hidden, saved)))),
    );
    runtime.shutdown_timeout(std::time::Duration::from_millis(500));
    result
}
