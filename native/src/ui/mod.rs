//! The native SiR Latency Monitor window: a port of renderer/index.html + app.js drawn
//! with egui. Layout numbers come straight from styles.css.

pub mod chart;
pub mod fmt;
pub mod icons;
pub mod kit;
pub mod theme;

mod overlays;
mod settings_view;
mod updates;
mod views;

use crate::core::{now_ms, Shared, Tone};
use crate::platform::{self, InstanceGuard};
use crate::settings_model::{Host, Settings};
use crate::systeminfo::GatewayInfo;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2, ViewportCommand};
use icons::Icon;
use kit::{f, fl, Kit, Layer};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::{Face, Pal, C, W, WHITE};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    Overview,
    Targets,
    Logging,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pane {
    Monitoring,
    Alerts,
    Appearance,
    Window,
    Web,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Host,
    Palette(usize),
}

/// Messages from the tray, background threads and dialogs.
pub enum UiMsg {
    Show,
    TogglePause,
    Quit,
    Detected(GatewayInfo),
    LogDir(Option<PathBuf>),
    Export(Option<PathBuf>),
    Color(ColorTarget, Option<String>),
}

struct ToastUi {
    title: String,
    message: String,
    tone: Tone,
    born: f64,
}

pub enum ConfirmAction {
    RemoveHost(Host),
    ResetSession,
    NewKey,
    EnableWebWan,
    ScopeWan,
}

pub struct Confirm {
    title: String,
    text: String,
    ok_label: String,
    danger: bool,
    action: ConfirmAction,
    born: f64,
}

pub struct HostModal {
    editing: Option<String>,
    label: String,
    address: String,
    category: String,
    mode: String,
    port: String,
    color: String,
    enabled: bool,
    error: Option<String>,
    born: f64,
    focus_pending: bool,
}

struct Tray {
    _icon: tray_icon::TrayIcon,
    pause: tray_icon::menu::MenuItem,
    paused: bool,
}

/// Saved like Electron's window-state.json.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WinState {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

pub fn window_state_file() -> PathBuf {
    crate::core::user_data_dir().join("window-state.json")
}

/// `readWindowState()` from main.js.
pub fn read_window_state() -> Option<WinState> {
    let text = std::fs::read_to_string(window_state_file()).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let width = v.get("width").and_then(Value::as_f64)?;
    let height = v.get("height").and_then(Value::as_f64)?;
    let width = width.round().clamp(1080.0, 8000.0) as f32;
    let height = height.round().clamp(700.0, 8000.0) as f32;
    let maximized = v.get("maximized").and_then(Value::as_bool).unwrap_or(false);
    let x = v.get("x").and_then(Value::as_f64).map(|n| n.round() as f32);
    let y = v.get("y").and_then(Value::as_f64).map(|n| n.round() as f32);
    if let (Some(x), Some(y)) = (x, y) {
        let visible = platform::work_areas()
            .iter()
            .any(|a| x + 80.0 > a[0] && x < a[0] + a[2] - 80.0 && y + 40.0 > a[1] && y < a[1] + a[3] - 40.0);
        if visible {
            return Some(WinState { x: Some(x), y: Some(y), width, height, maximized });
        }
    }
    Some(WinState { x: None, y: None, width, height, maximized })
}

fn write_window_state(state: &WinState) {
    let value = json!({
        "x": state.x.map(|v| v.round()),
        "y": state.y.map(|v| v.round()),
        "width": state.width.round(),
        "height": state.height.round(),
        "maximized": state.maximized,
    });
    let file = window_state_file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, value.to_string());
}

pub struct App {
    core: Shared,
    kit: Kit,
    instance: Arc<InstanceGuard>,
    tx: Sender<UiMsg>,
    rx: Receiver<UiMsg>,
    tray: Option<Tray>,

    s: Settings,
    rev: u64,
    pal_key: String,
    applied_on_top: Option<bool>,
    applied_login: Option<bool>,

    view: View,
    view_born: f64,
    scroll_reset: bool,
    pane: Pane,
    pane_born: f64,
    /// Time the graphs are drawn up to when smooth graphs are off: like the
    /// original, they only move when new probe results arrive.
    graph_now: i64,
    graph_rev: u64,
    chart_visible: HashSet<String>,
    known_hosts: HashSet<String>,
    toasts: Vec<ToastUi>,
    host_modal: Option<HostModal>,
    confirm: Option<Confirm>,
    detecting: bool,
    /// Target card being dragged to a new position: host id and the pointer's
    /// offset from the card's top-left corner.
    card_drag: Option<(String, Vec2)>,
    dialog_open: bool,

    alert_latency_edit: Option<String>,
    web_port_edit: Option<String>,

    hidden: bool,
    maximized: bool,
    normal: Option<WinState>,
    save_due: Option<Instant>,
    first_frame: bool,
    start_minimized: bool,
    exiting: bool,
    styled: bool,

    updates: updates::Updates,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, core: Shared, instance: InstanceGuard, start_hidden: bool, start_minimized: bool, saved: Option<WinState>) -> App {
        let ctx = cc.egui_ctx.clone();
        theme::install_fonts(&ctx);
        let s = core.settings();
        let pal = Pal::from_settings(&s);
        theme::apply_visuals(&ctx, &pal);
        let (tx, rx) = channel();

        let repaint_ctx = ctx.clone();
        core.set_repaint(Arc::new(move || repaint_ctx.request_repaint()));

        // Second-instance and installer signals.
        let instance = Arc::new(instance);
        {
            let instance = instance.clone();
            let tx = tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(250));
                if instance.quit_requested() {
                    let _ = tx.send(UiMsg::Quit);
                    ctx.request_repaint();
                }
                if instance.show_requested() {
                    let _ = tx.send(UiMsg::Show);
                    ctx.request_repaint();
                }
            });
        }

        let mut app = App {
            core,
            kit: Kit::new(pal),
            instance,
            tx,
            rx,
            tray: None,
            rev: u64::MAX,
            s,
            pal_key: String::new(),
            applied_on_top: None,
            applied_login: None,
            view: View::Overview,
            view_born: 0.0,
            scroll_reset: false,
            pane: Pane::Monitoring,
            pane_born: 0.0,
            graph_now: 0,
            graph_rev: u64::MAX,
            chart_visible: HashSet::new(),
            known_hosts: HashSet::new(),
            toasts: vec![],
            host_modal: None,
            confirm: None,
            detecting: false,
            card_drag: None,
            dialog_open: false,
            alert_latency_edit: None,
            web_port_edit: None,
            hidden: start_hidden,
            maximized: saved.map(|s| s.maximized).unwrap_or(false),
            normal: saved,
            save_due: None,
            first_frame: true,
            start_minimized,
            exiting: false,
            styled: false,
            updates: updates::Updates::default(),
        };
        app.sync_settings(&ctx);
        app
    }

    /* ------------------------------ settings ----------------------------- */

    /// `applySettings`: picks up a new settings revision from the backend.
    fn sync_settings(&mut self, ctx: &egui::Context) {
        let rev = self.core.settings_rev.load(std::sync::atomic::Ordering::SeqCst);
        if rev == self.rev {
            return;
        }
        self.rev = rev;
        self.s = self.core.settings();
        let pal = Pal::from_settings(&self.s);
        let key = format!("{pal:?}");
        if key != self.pal_key {
            self.pal_key = key;
            theme::apply_visuals(ctx, &pal);
            self.kit.pal = pal;
        }
        self.kit.flat = self.s.flat_style;
        // syncVisibleHosts
        let ids: Vec<String> = self.s.hosts.iter().map(|h| h.id.clone()).collect();
        for id in &ids {
            if !self.known_hosts.contains(id) {
                self.chart_visible.insert(id.clone());
            }
        }
        self.chart_visible.retain(|id| ids.contains(id));
        self.known_hosts = ids.into_iter().collect();
        self.apply_window_preferences(ctx);
    }

    /// `applyWindowPreferences()` in main.js.
    fn apply_window_preferences(&mut self, ctx: &egui::Context) {
        if self.applied_on_top != Some(self.s.always_on_top) {
            self.applied_on_top = Some(self.s.always_on_top);
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.s.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if self.s.minimize_to_tray {
            if self.tray.is_none() {
                self.tray = create_tray(ctx, self.tx.clone(), self.core.paused());
            }
        } else if self.tray.is_some() {
            self.tray = None;
            if self.hidden {
                self.show_window(ctx);
            }
        }
        if let Some(tray) = &mut self.tray {
            let paused = self.core.paused();
            if tray.paused != paused {
                tray.paused = paused;
                tray.pause.set_text(if paused { "Resume monitoring" } else { "Pause monitoring" });
            }
        }
        // Launch at login only for the installed build, never for test runs.
        if !cfg!(debug_assertions) && !crate::core::isolated() && self.applied_login != Some(self.s.launch_at_login) {
            self.applied_login = Some(self.s.launch_at_login);
            platform::set_login_item(self.s.launch_at_login);
        }
    }

    fn push(&self, patch: Value) {
        self.core.commit_settings(&patch);
    }

    /* ------------------------------- toasts ------------------------------ */

    fn toast(&mut self, title: impl Into<String>, message: impl Into<String>, tone: Tone, ctx: &egui::Context) {
        let born = ctx.input(|i| i.time);
        self.toasts.push(ToastUi { title: title.into(), message: message.into(), tone, born });
        while self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        ctx.request_repaint();
    }

    /* ------------------------------- window ------------------------------ */

    fn show_window(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn minimize(&mut self, ctx: &egui::Context) {
        if self.s.minimize_to_tray && self.tray.is_some() {
            self.hidden = true;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }

    fn toggle_maximize(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!self.maximized));
    }

    fn quit(&mut self) {
        if self.exiting {
            return;
        }
        self.exiting = true;
        if let Some(state) = self.current_state() {
            write_window_state(&state);
        }
        self.core.shutdown();
        self.tray = None;
        std::process::exit(0);
    }

    fn current_state(&self) -> Option<WinState> {
        let mut state = self.normal?;
        state.maximized = self.maximized;
        Some(state)
    }

    /// Tracks the window's normal bounds and saves them 450 ms after a change.
    fn track_window(&mut self, ctx: &egui::Context) {
        let (outer, inner, maximized, minimized, focused) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.maximized.unwrap_or(false), v.minimized.unwrap_or(false), v.focused.unwrap_or(false))
        });
        self.core.focused.store(focused && !self.hidden, std::sync::atomic::Ordering::SeqCst);
        let mut changed = maximized != self.maximized;
        self.maximized = maximized;
        if !maximized && !minimized && !self.hidden {
            if let (Some(outer), Some(inner)) = (outer, inner) {
                let next = WinState {
                    x: Some(outer.min.x),
                    y: Some(outer.min.y),
                    width: inner.width(),
                    height: inner.height(),
                    maximized: false,
                };
                let differs = match self.normal {
                    Some(prev) => {
                        prev.x.map(|x| (x - outer.min.x).abs() > 0.5).unwrap_or(true)
                            || prev.y.map(|y| (y - outer.min.y).abs() > 0.5).unwrap_or(true)
                            || (prev.width - next.width).abs() > 0.5
                            || (prev.height - next.height).abs() > 0.5
                    }
                    None => true,
                };
                if differs {
                    self.normal = Some(next);
                    changed = true;
                }
            }
        }
        if changed && !self.first_frame {
            self.save_due = Some(Instant::now() + Duration::from_millis(450));
        }
        if let Some(due) = self.save_due {
            let now = Instant::now();
            if now >= due {
                self.save_due = None;
                if let Some(state) = self.current_state() {
                    write_window_state(&state);
                }
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
    }

    fn handle_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                UiMsg::Show => self.show_window(ctx),
                UiMsg::Quit => self.quit(),
                UiMsg::TogglePause => self.core.toggle_pause(),
                UiMsg::Detected(g) => {
                    self.detecting = false;
                    let msg = match &g.gateway {
                        Some(gw) => format!("{}{}", gw, g.gateway_interface.as_ref().map(|i| format!(" · {i}")).unwrap_or_default()),
                        None => "No default gateway found".into(),
                    };
                    self.toast("Network detected", msg, Tone::Info, ctx);
                }
                UiMsg::LogDir(dir) => {
                    self.dialog_open = false;
                    if let Some(dir) = dir {
                        let text = dir.to_string_lossy().to_string();
                        self.push(json!({ "logging": { "dir": text } }));
                        let shown = self.core.log_info().map(|i| i.dir).filter(|d| !d.is_empty()).unwrap_or(text);
                        self.toast("Log folder updated", shown, Tone::Info, ctx);
                    }
                }
                UiMsg::Export(path) => {
                    self.dialog_open = false;
                    if let Some(path) = path {
                        let (csv, rows) = self.core.export_session_csv();
                        match std::fs::write(&path, csv.as_bytes()) {
                            Ok(()) => self.toast(
                                "Session exported",
                                format!("{} rows written to {}", fmt::group(rows as u64), path.display()),
                                Tone::Info,
                                ctx,
                            ),
                            Err(err) => self.toast("Export failed", err.to_string(), Tone::Danger, ctx),
                        }
                    }
                }
                UiMsg::Color(target, color) => {
                    self.dialog_open = false;
                    let Some(color) = color else { continue };
                    match target {
                        ColorTarget::Host => {
                            if let Some(m) = &mut self.host_modal {
                                m.color = color;
                            }
                        }
                        ColorTarget::Palette(index) => {
                            let mut palette = self.current_palette();
                            palette[index] = color;
                            self.push(palette_patch(&palette, true));
                        }
                    }
                }
            }
        }
        for t in self.core.take_toasts() {
            self.toast(t.title, t.message, t.tone, ctx);
        }
    }

    /// The eight palette colours shown in the editor.
    fn current_palette(&self) -> [String; 8] {
        let a = &self.s.appearance;
        if crate::palette::custom_active(&self.s) {
            [a.accent.clone(), a.bg.clone(), a.surface.clone(), a.text.clone(), a.muted.clone(), a.good.clone(), a.warn.clone(), a.bad.clone()]
        } else {
            let d = if self.s.theme == "light" { theme::DEFAULT_LIGHT } else { theme::DEFAULT_DARK };
            d.map(String::from)
        }
    }

    fn pick_color(&mut self, target: ColorTarget, initial: String) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let owner = platform::main_hwnd();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let chosen = platform::choose_color(owner, &initial);
            let _ = tx.send(UiMsg::Color(target, chosen));
        });
    }

    /* ------------------------------- actions ----------------------------- */

    fn set_view(&mut self, view: View, ctx: &egui::Context) {
        if self.view != view {
            self.scroll_reset = true;
        }
        self.view = view;
        self.view_born = ctx.input(|i| i.time);
        self.kit.open_select = None;
        if view == View::Settings {
            self.alert_latency_edit = None;
            self.web_port_edit = None;
        }
    }

    fn set_sidebar_collapsed(&mut self, collapsed: bool) {
        self.push(json!({ "sidebarCollapsed": collapsed }));
    }

    fn open_host_modal(&mut self, host_id: Option<&str>, ctx: &egui::Context) {
        let host = host_id.and_then(|id| self.s.hosts.iter().find(|h| h.id == id)).cloned();
        let color = match &host {
            Some(h) => h.color.clone(),
            None => crate::settings_model::HOST_COLORS[self.s.hosts.len() % crate::settings_model::HOST_COLORS.len()].to_string(),
        };
        self.host_modal = Some(HostModal {
            editing: host.as_ref().map(|h| h.id.clone()),
            label: host.as_ref().map(|h| h.label.clone()).unwrap_or_default(),
            address: host.as_ref().map(|h| h.address.clone()).unwrap_or_default(),
            category: host.as_ref().map(|h| h.category.clone()).unwrap_or_else(|| "local".into()),
            mode: host.as_ref().map(|h| h.mode.clone()).unwrap_or_else(|| "icmp".into()),
            port: host.as_ref().map(|h| h.port.to_string()).unwrap_or_else(|| "443".into()),
            color,
            enabled: host.as_ref().map(|h| h.enabled).unwrap_or(true),
            error: None,
            born: ctx.input(|i| i.time),
            focus_pending: true,
        });
        self.kit.open_select = None;
    }

    fn ask(&mut self, title: &str, text: String, ok_label: &str, danger: bool, action: ConfirmAction, ctx: &egui::Context) {
        self.confirm = Some(Confirm {
            title: title.into(),
            text,
            ok_label: ok_label.into(),
            danger,
            action,
            born: ctx.input(|i| i.time),
        });
        self.kit.open_select = None;
    }

    fn remove_host(&mut self, host: &Host, ctx: &egui::Context) {
        self.ask(
            "Remove target?",
            format!("SiR Latency Monitor will stop monitoring {} ({}). Existing log files are kept.", host.label, host.address),
            "Remove",
            true,
            ConfirmAction::RemoveHost(host.clone()),
            ctx,
        );
    }

    fn toggle_host(&mut self, host: &Host, ctx: &egui::Context) {
        let enabling = !host.enabled;
        match self.core.update_host(&host.id, json!({ "enabled": enabling })) {
            Ok(()) => {
                let (title, msg) = if enabling {
                    ("Target enabled", format!("{} resumes probing.", host.label))
                } else {
                    ("Target disabled", format!("{} stays configured but is not probed.", host.label))
                };
                self.toast(title, msg, Tone::Info, ctx);
            }
            Err(err) => self.toast("Could not update target", err, Tone::Danger, ctx),
        }
    }

    fn resolve_confirm(&mut self, ok: bool, ctx: &egui::Context) {
        let Some(confirm) = self.confirm.take() else { return };
        if !ok {
            return;
        }
        match confirm.action {
            ConfirmAction::RemoveHost(host) => {
                self.core.remove_host(&host.id);
                self.toast("Target removed", host.label, Tone::Info, ctx);
            }
            ConfirmAction::ResetSession => {
                self.core.reset_session();
                self.chart_visible = self.s.hosts.iter().map(|h| h.id.clone()).collect();
                self.known_hosts = self.chart_visible.clone();
                self.toast("Session reset", "Chart history and statistics were cleared.", Tone::Info, ctx);
            }
            ConfirmAction::NewKey => {
                self.core.regenerate_web_token();
                self.toast("Access key changed", "Copy the updated link from Web access.", Tone::Info, ctx);
            }
            ConfirmAction::EnableWebWan => self.push(json!({ "web": { "enabled": true } })),
            ConfirmAction::ScopeWan => self.push(json!({ "web": { "scope": "wan" } })),
        }
    }

    fn copy_web_link(&mut self, url: Option<String>, ctx: &egui::Context) {
        match self.core.web_copy_link(url.as_deref()) {
            Ok(link) => {
                ctx.copy_text(link.clone());
                self.toast("Link copied", link, Tone::Info, ctx);
            }
            Err(err) => self.toast("Could not copy link", err, Tone::Danger, ctx),
        }
    }

    fn open_web(&mut self, ctx: &egui::Context) {
        if let Err(err) = self.core.open_web() {
            self.toast("Could not open browser", err, Tone::Danger, ctx);
        }
    }

    fn web_quick(&mut self, ctx: &egui::Context) {
        let info = self.core.web_info();
        let running = info.get("running").and_then(Value::as_bool).unwrap_or(false);
        let error = info.get("error").map(|e| !e.is_null()).unwrap_or(false);
        if self.s.web.enabled && running && !error {
            self.open_web(ctx);
        } else {
            self.set_view(View::Settings, ctx);
            self.pane = Pane::Web;
            self.pane_born = ctx.input(|i| i.time);
        }
    }

    fn detect_network(&mut self) {
        if self.detecting {
            return;
        }
        self.detecting = true;
        let core = self.core.clone();
        let tx = self.tx.clone();
        self.core.rt.spawn(async move {
            let info = core.refresh_gateway().await;
            let _ = tx.send(UiMsg::Detected(info));
            core.repaint();
        });
    }

    fn choose_log_dir(&mut self) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let dir = self.core.log_dir();
        let _ = std::fs::create_dir_all(&dir);
        let tx = self.tx.clone();
        let core = self.core.clone();
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new().set_title("Choose a folder for latency logs").set_directory(&dir).pick_folder();
            let _ = tx.send(UiMsg::LogDir(picked));
            core.repaint();
        });
    }

    fn export_session(&mut self) {
        if self.dialog_open {
            return;
        }
        self.dialog_open = true;
        let docs = std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents")).unwrap_or_default();
        let name = format!("sir-latency-session-{}.csv", chrono::Local::now().format("%Y-%m-%d"));
        let tx = self.tx.clone();
        let core = self.core.clone();
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Export session data")
                .set_directory(&docs)
                .set_file_name(&name)
                .add_filter("CSV", &["csv"])
                .save_file();
            let _ = tx.send(UiMsg::Export(picked));
            core.repaint();
        });
    }

    fn open_log_dir(&mut self, ctx: &egui::Context) {
        if let Err(err) = self.core.open_log_dir() {
            self.toast("Could not open folder", err, Tone::Danger, ctx);
        }
    }

    /* ------------------------------ keyboard ----------------------------- */

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (esc, ctrl_n, ctrl_b, digit) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let digit = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4].iter().position(|k| ctrl && i.key_pressed(*k));
            (i.key_pressed(egui::Key::Escape), ctrl && i.key_pressed(egui::Key::N), ctrl && i.key_pressed(egui::Key::B), digit)
        });
        if esc {
            if self.kit.open_select.is_some() {
                self.kit.open_select = None;
            } else if self.confirm.is_some() {
                self.resolve_confirm(false, ctx);
            } else if self.host_modal.is_some() {
                self.host_modal = None;
            }
        }
        if ctrl_n && self.host_modal.is_none() {
            self.open_host_modal(None, ctx);
        }
        if let Some(index) = digit {
            let view = [View::Overview, View::Targets, View::Logging, View::Settings][index];
            self.set_view(view, ctx);
        }
        if ctrl_b {
            let next = !self.s.sidebar_collapsed;
            self.set_sidebar_collapsed(next);
        }
    }

    /* ------------------------------ painting ----------------------------- */

    fn paint_background(&mut self, ui: &Ui, rect: Rect) {
        let p = self.kit.pal.clone();
        ui.painter().rect_filled(rect, 0.0, p.bg.c32());
        let (a, b, c, s1, s2, s3) = if p.light { (0.12, 0.06, 0.06, 0.62, 0.58, 0.62) } else { (0.11, 0.07, 0.05, 0.60, 0.56, 0.60) };
        let layers = [
            Layer::Radial { rx: 1100.0, ry: 640.0, x: 8.0, y: -12.0, color: p.accent.fade(a), stop: s1 },
            Layer::Radial { rx: 900.0, ry: 520.0, x: 102.0, y: -6.0, color: p.violet.fade(b), stop: s2 },
            Layer::Radial { rx: 900.0, ry: 700.0, x: 55.0, y: 118.0, color: p.accent2.fade(c), stop: s3 },
        ];
        self.kit.bg(ui, rect, 0.0, &layers, None);
    }

    fn topbar(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        ui.painter().rect_filled(rect, 0.0, p.bg.fade(0.72).c32());
        self.kit.hline(ui, rect.left(), rect.right(), rect.bottom() - 1.0);

        // Drag region first, so buttons painted later win the hit test.
        let drag = ui.interact(rect, Id::new("topbar-drag"), Sense::click_and_drag());
        if drag.double_clicked() {
            self.toggle_maximize(&ctx);
        } else if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let cy = rect.center().y;
        // Brand mark
        let mark = Rect::from_center_size(Pos2::new(rect.left() + 18.0 + 15.0, cy), Vec2::splat(30.0));
        self.brand_mark(ui, mark, 10.0, 22.0);
        let tx = mark.right() + 11.0;
        let name_font = fl(Face::Display, W::S650, 14.5, -0.01);
        let sub_font = fl(Face::Text, W::S600, 10.5, 0.04);
        let top = cy - (14.5 * 1.12 + 10.5 * 1.12) / 2.0;
        let r1 = self.kit.text(ui, Pos2::new(tx, top + 14.5 * 1.12 / 2.0), Align2::LEFT_CENTER, "SiR", &name_font, p.text);
        let r2 = self.kit.text(ui, Pos2::new(tx, top + 14.5 * 1.12 + 10.5 * 1.12 / 2.0), Align2::LEFT_CENTER, "LATENCY MONITOR", &sub_font, p.dim);
        let brand_right = r1.right().max(r2.right());

        // Sidebar toggle
        let collapsed = self.s.sidebar_collapsed;
        let tr = Rect::from_center_size(Pos2::new(brand_right + 14.0 - 2.0 + 15.0, cy), Vec2::splat(30.0));
        if collapsed {
            ui.painter().rect_filled(tr, 8.0, p.accent_soft.c32());
        }
        let (c, hc) = if collapsed { (p.accent_text, p.accent_text) } else { (p.muted, p.text) };
        let hover_bg = if collapsed { C::TRANSPARENT } else { p.muted.fade(0.12) };
        let resp = self.kit.icon_btn(ui, tr, Id::new("btn-sidebar"), Icon::Sidebar, 15.0, c, hc, hover_bg, 8.0);
        let resp = resp.on_hover_text(if collapsed { "Expand sidebar" } else { "Collapse sidebar" });
        if resp.clicked() {
            self.set_sidebar_collapsed(!collapsed);
        }

        // Right side: live chip, web, pause, window controls.
        let right = rect.right();
        let wc_w = 46.0;
        let close = Rect::from_min_max(Pos2::new(right - wc_w, rect.top()), Pos2::new(right, rect.bottom() - 1.0));
        let maxr = close.translate(Vec2::new(-wc_w, 0.0));
        let minr = maxr.translate(Vec2::new(-wc_w, 0.0));
        if self.window_control(ui, minr, "wc-min", Icon::Minimize, false).clicked() {
            self.minimize(&ctx);
        }
        let max_icon = if self.maximized { Icon::Restore } else { Icon::Maximize };
        let resp = self.window_control(ui, maxr, "wc-max", max_icon, false);
        let resp = resp.on_hover_text(if self.maximized { "Restore" } else { "Maximize" });
        if resp.clicked() {
            self.toggle_maximize(&ctx);
        }
        if self.window_control(ui, close, "wc-close", Icon::Close, true).on_hover_text("Close").clicked() {
            self.quit();
        }

        let paused = self.core.paused();
        let pause_r = Rect::from_center_size(Pos2::new(minr.left() - 4.0 - 10.0 - 15.0, cy), Vec2::splat(30.0));
        let resp = self.kit.icon_btn(ui, pause_r, Id::new("btn-pause-top"), if paused { Icon::Play } else { Icon::Pause }, 15.0, p.muted, p.text, p.muted.fade(0.12), 8.0);
        if resp.on_hover_text(if paused { "Resume monitoring" } else { "Pause monitoring" }).clicked() {
            self.core.toggle_pause();
        }

        let web_r = pause_r.translate(Vec2::new(-40.0, 0.0));
        let info = self.core.web_info();
        let running = info.get("running").and_then(Value::as_bool).unwrap_or(false);
        let error = info.get("error").map(|e| !e.is_null()).unwrap_or(false);
        let active = self.s.web.enabled && running && !error;
        let web_resp = ui.interact(web_r, Id::new("btn-web"), Sense::click());
        let hovered = web_resp.hovered();
        if active {
            let g = C::hex("#34d399");
            ui.painter().rect_stroke(web_r.expand(1.5), 9.5, Stroke::new(3.0, g.alpha(0.06).c32()), egui::StrokeKind::Middle);
            ui.painter().rect_filled(web_r, 8.0, g.alpha(if hovered { 0.16 } else { 0.12 }).c32());
            ui.painter().rect_stroke(web_r, 8.0, Stroke::new(1.0, g.alpha(0.22).c32()), egui::StrokeKind::Inside);
            let color = if hovered { C::hex("#6ee7b7") } else { g };
            self.kit.icon(ui, Icon::Globe, web_r.center(), 15.0, 1.6, color);
        } else {
            if hovered {
                ui.painter().rect_filled(web_r, 8.0, p.muted.fade(0.12).c32());
            }
            self.kit.icon(ui, Icon::Globe, web_r.center(), 15.0, 1.6, if hovered { p.text } else { p.dim });
        }
        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let title = if !self.s.web.enabled {
            "Web dashboard is off (click to open Web access settings)"
        } else if error {
            "Web dashboard error (click for details)"
        } else if active {
            "Web dashboard is active (click to open)"
        } else {
            "Web dashboard is starting (click for details)"
        };
        if web_resp.on_hover_text(title).clicked() {
            self.web_quick(&ctx);
        }

        // Live chip
        let chip_font = fl(Face::Text, W::B700, 10.5, 0.09);
        let label = if paused { "PAUSED" } else { "LIVE" };
        let tw = self.kit.width(ui, label, &chip_font);
        let cw = 1.0 + 11.0 + 7.0 + 7.0 + tw + 11.0 + 1.0;
        let chip = Rect::from_min_size(Pos2::new(web_r.left() - 10.0 - cw, cy - 13.0), Vec2::new(cw, 26.0));
        let tone = if paused { p.amber } else { p.green };
        ui.painter().rect_filled(chip, 13.0, tone.fade(if paused { 0.10 } else { 0.09 }).c32());
        ui.painter().rect_stroke(chip, 13.0, Stroke::new(1.0, tone.fade(if paused { 0.32 } else { 0.28 }).c32()), egui::StrokeKind::Inside);
        let dot = Pos2::new(chip.left() + 12.0 + 3.5, cy);
        if paused {
            ui.painter().circle_filled(dot, 3.5, tone.alpha(0.85).c32());
        } else {
            let t = (ctx.input(|i| i.time) % 2.0) as f32 / 2.0;
            if t < 0.7 {
                let k = t / 0.7;
                ui.painter().circle_filled(dot, 3.5 + 7.0 * k, p.green.fade(0.45 * (1.0 - k)).c32());
            }
            ui.painter().circle_filled(dot, 3.5, tone.c32());
        }
        self.kit.text(ui, Pos2::new(dot.x + 3.5 + 7.0, cy), Align2::LEFT_CENTER, label, &chip_font, tone);
    }

    fn window_control(&mut self, ui: &mut Ui, rect: Rect, id: &str, icon: Icon, close: bool) -> egui::Response {
        let p = self.kit.pal.clone();
        let resp = ui.interact(rect, Id::new(id), Sense::click());
        let t = ui.ctx().animate_bool_with_time(Id::new(id).with("h"), resp.hovered(), 0.15);
        let (bg, fg) = if close {
            (C::hex("#e81123").alpha(t), p.muted.lerp(WHITE, t))
        } else {
            (p.muted.fade(0.14 * t), p.muted.lerp(p.text, t))
        };
        if t > 0.0 {
            ui.painter().rect_filled(rect, 0.0, bg.c32());
        }
        self.kit.icon(ui, icon, rect.center(), 15.0, 1.6, fg);
        resp
    }

    /// `.brand-mark` (30 px in the top bar, 38 px on the About page).
    fn brand_mark(&mut self, ui: &Ui, rect: Rect, radius: f32, icon: f32) {
        let p = self.kit.pal.clone();
        self.kit.shadow(ui.painter(), rect, radius, 8.0, 18.0, -8.0, p.accent.fade(0.75));
        let layers = [Layer::Grad(145.0, vec![(0.0, p.accent.mix(0.55, WHITE)), (0.45, p.accent), (1.0, p.accent.mix(0.62, theme::BLACK))])];
        self.kit.bg(ui, rect, radius, &layers, None);
        ui.painter().hline((rect.left() + radius * 0.7)..=(rect.right() - radius * 0.7), rect.top() + 0.5, Stroke::new(1.0, WHITE.alpha(0.4).c32()));
        self.kit.icon(ui, Icon::Brand, rect.center(), icon, 2.6, p.accent_contrast);
    }

    fn sidebar(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let collapsed = self.s.sidebar_collapsed;
        self.kit.bg(ui, rect, 0.0, &[Layer::Grad(180.0, vec![(0.0, WHITE.alpha(0.016)), (0.4, C::TRANSPARENT)])], None);
        let ppp = ctx.pixels_per_point();
        ui.painter().vline(rect.right() - 0.5 / ppp, rect.top()..=rect.bottom(), Stroke::new(1.0 / ppp, p.stroke.c32()));

        let pad = if collapsed { 9.0 } else { 14.0 };
        let x0 = rect.left() + pad;
        let x1 = rect.right() - 1.0 - pad;
        let mut y = rect.top() + 20.0;
        if !collapsed {
            let font = fl(Face::Text, W::B700, 10.0, 0.12);
            self.kit.text(ui, Pos2::new(x0 + 10.0, y + 7.25), Align2::LEFT_CENTER, "MONITOR", &font, p.dim);
            y += 14.5 + 9.0 + 4.0;
        }
        let logging_on = self.core.log_info().map(|i| i.enabled).unwrap_or(self.s.logging.enabled);
        let items = [
            (View::Overview, Icon::NavOverview, "Overview"),
            (View::Targets, Icon::NavTargets, "Targets"),
            (View::Logging, Icon::NavLogging, "Logging"),
            (View::Settings, Icon::NavSettings, "Settings"),
        ];
        for (view, icon, label) in items {
            let r = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + 40.0));
            let id = Id::new(("nav", label));
            let resp = ui.interact(r, id, Sense::click());
            let active = self.view == view;
            let t = ctx.animate_bool_with_time(id.with("h"), resp.hovered(), 0.16);
            if active {
                let layers = [Layer::Linear(100.0, p.accent_soft, p.muted.fade(0.05))];
                self.kit.bg(ui, r, 11.0, &layers, Some(p.accent.fade(0.18)));
                let bar = Rect::from_min_max(Pos2::new(r.left() - if collapsed { 10.0 } else { 15.0 }, r.top() + 10.0), Pos2::new(r.left() - if collapsed { 7.0 } else { 12.0 }, r.bottom() - 10.0));
                self.kit.shadow(ui.painter(), bar, 2.0, 0.0, 14.0, 0.0, p.accent.fade(0.6));
                self.kit.bg(ui, bar, 0.0, &[Layer::Linear(180.0, p.accent, p.accent2)], None);
            } else if t > 0.0 {
                ui.painter().rect_filled(r, 11.0, p.muted.fade(0.08 * t).c32());
            }
            let fg = if active { p.text } else { p.muted.lerp(p.text, t) };
            let icon_color = if active { p.accent_text } else { fg };
            let icon_x = if collapsed { r.center().x } else { r.left() + 12.0 + 9.0 };
            self.kit.icon(ui, icon, Pos2::new(icon_x, r.center().y), 18.0, 1.6, icon_color);
            if !collapsed {
                let font = fl(Face::Text, W::S600, 13.0, -0.005);
                self.kit.text(ui, Pos2::new(r.left() + 41.0, r.center().y), Align2::LEFT_CENTER, label, &font, fg);
                if view == View::Targets {
                    let count = self.s.hosts.len().to_string();
                    let cf = f(Face::Text, W::B700, 10.5);
                    let w = (self.kit.width(ui, &count, &cf) + 12.0).max(22.0);
                    let cr = Rect::from_min_size(Pos2::new(r.right() - 12.0 - w, r.center().y - 9.5), Vec2::new(w, 19.0));
                    ui.painter().rect_filled(cr, 6.0, p.muted.fade(0.12).c32());
                    self.kit.text(ui, cr.center(), Align2::CENTER_CENTER, &count, &cf, p.muted);
                }
                if view == View::Logging && logging_on {
                    let c = Pos2::new(r.right() - 12.0 - 3.5, r.center().y);
                    if !self.kit.flat {
                ui.painter().circle_filled(c, 7.0, p.green.fade(0.12).c32());
            }
                    ui.painter().circle_filled(c, 3.5, p.green.c32());
                }
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let resp = if collapsed { resp.on_hover_text(label) } else { resp };
            if resp.clicked() {
                self.set_view(view, &ctx);
            }
            y += 43.0;
        }

        // Foot
        let foot_h = if collapsed { 10.0 + 30.0 + 2.0 } else { 12.0 + 30.0 + 2.0 };
        let foot_top = rect.bottom() - 14.0 - foot_h;
        let light = self.s.theme == "light";
        let tr = if collapsed {
            Rect::from_center_size(Pos2::new((x0 + x1) / 2.0, foot_top + 10.0 + 15.0), Vec2::splat(30.0))
        } else {
            Rect::from_min_size(Pos2::new(x0 + 6.0, foot_top + 12.0), Vec2::splat(30.0))
        };
        let resp = self.kit.icon_btn(ui, tr, Id::new("theme-toggle"), if light { Icon::Sun } else { Icon::Moon }, 15.0, p.muted, p.text, p.muted.fade(0.12), 8.0);
        if resp.on_hover_text("Toggle theme").clicked() {
            let next = if light { "dark" } else { "light" };
            self.push(json!({ "theme": next }));
        }
        if !collapsed {
            let vf = f(Face::Text, W::S600, 10.5);
            self.kit.text(ui, Pos2::new(x1 - 6.0, tr.center().y), Align2::RIGHT_CENTER, &format!("v{}", self.core.version), &vf, p.dim);
            self.session_card(ui, x0, x1, foot_top - 4.0);
        }
    }

    /// `.session-card`, bottom-aligned at `bottom`.
    fn session_card(&mut self, ui: &mut Ui, x0: f32, x1: f32, bottom: f32) {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let row_h = 25.6;
        let h = 2.0 + 13.0 + 14.5 + 10.0 + row_h * 3.0 + 8.0 + 28.0 + 11.0;
        let card = Rect::from_min_max(Pos2::new(x0, bottom - h), Pos2::new(x1, bottom));
        self.kit.shadow_soft(ui.painter(), card, 14.0);
        self.kit.bg(ui, card, 14.0, &[Layer::Linear(170.0, WHITE.alpha(0.038), WHITE.alpha(0.012))], Some(p.stroke));
        let lx = card.left() + 15.0;
        let rx = card.right() - 15.0;
        let mut y = card.top() + 1.0 + 13.0;
        let title_font = fl(Face::Text, W::B700, 10.0, 0.1);
        self.kit.text(ui, Pos2::new(lx, y + 7.25), Align2::LEFT_CENTER, "THIS SESSION", &title_font, p.dim);
        let paused = self.core.paused();
        let live_font = fl(Face::Text, W::B700, 10.0, 0.04);
        let live = if paused { "PAUSED" } else { "LIVE" };
        let tone = if paused { p.amber } else { p.green };
        let lr = self.kit.text(ui, Pos2::new(rx, y + 7.25), Align2::RIGHT_CENTER, live, &live_font, tone);
        ui.painter().circle_filled(Pos2::new(lr.left() - 4.0 - 2.5, y + 7.25), 2.5, tone.c32());
        y += 14.5 + 10.0;

        let agg = self.aggregate();
        let session_start = *self.core.session_start.lock();
        let label_font = f(Face::Text, W::R400, 11.5);
        let value_font = f(Face::Text, W::S600, 12.0);
        let loss_tone = if agg.loss <= 0.05 { p.text } else if agg.loss < 2.0 { p.amber } else { p.red };
        let rows = [
            ("Uptime", fmt::fmt_uptime(now_ms() - session_start), p.text),
            ("Probes", fmt::group(agg.probes), p.text),
            ("Packet loss", format!("{}%", fmt::to_fixed(agg.loss, 1)), loss_tone),
        ];
        for (label, value, color) in rows {
            let cy = y + row_h / 2.0;
            self.kit.text(ui, Pos2::new(lx, cy), Align2::LEFT_CENTER, label, &label_font, p.muted);
            self.kit.text(ui, Pos2::new(rx, cy), Align2::RIGHT_CENTER, &value, &value_font, color);
            y += row_h;
        }
        y += 8.0;
        let br = Rect::from_min_max(Pos2::new(lx, y), Pos2::new(rx, y + 28.0));
        let resp = ui.interact(br, Id::new("side-logging"), Sense::click());
        let hovered = resp.hovered();
        let bgc = if p.light { C::rgba(15, 23, 42, 0.04) } else { C::rgba(0, 0, 0, 0.12) };
        self.kit.bg(ui, br, 8.0, &[Layer::Solid(bgc)], Some(if hovered { p.stroke_strong } else { p.stroke }));
        let info = self.core.log_info();
        let (text, on) = match &info {
            Some(i) if i.enabled => (
                if i.last_error.is_some() { "Logging error".to_string() } else { format!("Logging · {} rows", fmt::group(i.rows)) },
                true,
            ),
            _ => ("Logging off".to_string(), false),
        };
        let dot = Pos2::new(br.left() + 9.0 + 5.0, br.center().y + 2.0);
        self.status_dot(ui, dot, if on { DotState::On } else { DotState::Off });
        let tf = fl(Face::Text, W::S600, 10.5, 0.02);
        self.kit.text_clip(ui, Pos2::new(dot.x + 5.0 + 7.0, br.center().y), Align2::LEFT_CENTER, &text, &tf, if hovered { p.muted } else { p.dim }, rx - dot.x - 20.0);
        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.on_hover_text("Open logging settings").clicked() {
            self.set_view(View::Logging, &ctx);
        }
    }

    /// `.status-dot` (10 px with a 4 px halo).
    fn status_dot(&self, ui: &Ui, center: Pos2, state: DotState) {
        let p = &self.kit.pal;
        let (color, ring) = match state {
            DotState::On => (p.green, p.green.fade(0.22)),
            DotState::Err => (p.red, p.red.fade(0.20)),
            DotState::Off => (p.dim, p.dim.fade(0.20)),
        };
        if state == DotState::On {
            self.kit.shadow(ui.painter(), Rect::from_center_size(center, Vec2::splat(10.0)), 5.0, 0.0, 16.0, 0.0, p.green.fade(0.4));
        }
        ui.painter().circle_filled(center, 9.0, ring.c32());
        ui.painter().circle_filled(center, 5.0, color.c32());
    }

    /// `aggregate()` from app.js.
    /// The `now` the chart and sparklines use. Smooth graphs scroll every
    /// frame; otherwise the time only advances when a probe result lands.
    pub(super) fn graph_now(&mut self) -> i64 {
        let now = crate::core::now_ms();
        if self.s.smooth_graphs {
            self.graph_rev = u64::MAX;
            self.graph_now = now;
            return now;
        }
        let rev: u64 = self.core.stats.lock().values().map(|s| s.sent).sum();
        if rev != self.graph_rev {
            self.graph_rev = rev;
            self.graph_now = now;
        }
        self.graph_now
    }

    fn aggregate(&self) -> Agg {
        let mut r = Agg::default();
        let stats = self.core.stats.lock();
        let (mut wan_sum, mut lost, mut sent, mut jit_sum) = (0.0, 0u64, 0u64, 0.0);
        for host in self.s.hosts.iter().filter(|h| h.enabled) {
            r.total += 1;
            let Some(st) = stats.get(&host.id) else { continue };
            sent += st.sent;
            lost += st.lost;
            r.probes += st.sent;
            if st.last_ok {
                r.online += 1;
            }
            if host.category == "wan" {
                if st.last_ok {
                    if let Some(last) = st.last {
                        wan_sum += last;
                        r.wan_count += 1;
                    }
                }
                if let Some(j) = crate::model::host_jitter(st) {
                    jit_sum += j;
                    r.jitter_count += 1;
                }
            }
        }
        r.wan = if r.wan_count > 0 { Some(wan_sum / r.wan_count as f64) } else { None };
        r.loss = if sent > 0 { lost as f64 / sent as f64 * 100.0 } else { 0.0 };
        r.jitter = if r.jitter_count > 0 { Some(jit_sum / r.jitter_count as f64) } else { None };
        r
    }

    /// Custom resize borders for the frameless window.
    fn resize_edges(&mut self, ui: &mut Ui, rect: Rect) {
        if self.maximized {
            return;
        }
        use egui::{CursorIcon as Cu, ResizeDirection as D};
        let b = 5.0;
        let zones = [
            (Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + b * 2.0, rect.top() + b * 2.0)), D::NorthWest, Cu::ResizeNorthWest),
            (Rect::from_min_max(Pos2::new(rect.right() - b * 2.0, rect.top()), Pos2::new(rect.right(), rect.top() + b * 2.0)), D::NorthEast, Cu::ResizeNorthEast),
            (Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - b * 2.0), Pos2::new(rect.left() + b * 2.0, rect.bottom())), D::SouthWest, Cu::ResizeSouthWest),
            (Rect::from_min_max(Pos2::new(rect.right() - b * 2.0, rect.bottom() - b * 2.0), rect.right_bottom()), D::SouthEast, Cu::ResizeSouthEast),
            (Rect::from_min_max(rect.left_top(), Pos2::new(rect.right(), rect.top() + b)), D::North, Cu::ResizeNorth),
            (Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - b), rect.right_bottom()), D::South, Cu::ResizeSouth),
            (Rect::from_min_max(rect.left_top(), Pos2::new(rect.left() + b, rect.bottom())), D::West, Cu::ResizeWest),
            (Rect::from_min_max(Pos2::new(rect.right() - b, rect.top()), rect.right_bottom()), D::East, Cu::ResizeEast),
        ];
        let layer = egui::LayerId::new(egui::Order::Debug, Id::new("resize-edges"));
        let mut edge_ui = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(rect));
        for (i, (zone, dir, cursor)) in zones.into_iter().enumerate() {
            let resp = edge_ui.interact(zone, Id::new(("resize", i)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(cursor);
            }
            if resp.drag_started() {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(dir));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DotState {
    On,
    Off,
    Err,
}

#[derive(Default)]
struct Agg {
    wan: Option<f64>,
    wan_count: u64,
    online: u64,
    total: u64,
    loss: f64,
    probes: u64,
    jitter: Option<f64>,
    jitter_count: u64,
}

fn palette_patch(p: &[String; 8], custom: bool) -> Value {
    json!({ "appearance": {
        "custom": custom,
        "accent": p[0], "bg": p[1], "surface": p[2], "text": p[3],
        "muted": p[4], "good": p[5], "warn": p[6], "bad": p[7],
    }})
}

fn create_tray(ctx: &egui::Context, tx: Sender<UiMsg>, paused: bool) -> Option<Tray> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, TrayIconBuilder, TrayIconEvent};
    let open = MenuItem::new("Open SiR Latency Monitor", true, None);
    let pause = MenuItem::new(if paused { "Resume monitoring" } else { "Pause monitoring" }, true, None);
    let quit = MenuItem::new("Quit SiR Latency Monitor", true, None);
    let menu = Menu::new();
    menu.append(&open).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&pause).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&quit).ok()?;
    let mut builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        // Menu on right click only: a single left click does nothing.
        .with_menu_on_left_click(false)
        .with_tooltip("SiR Latency Monitor");
    if let Ok(icon) = tray_icon::Icon::from_resource(1, Some((32, 32))) {
        builder = builder.with_icon(icon);
    }
    let icon = builder.build().ok()?;
    let (open_id, pause_id, quit_id) = (open.id().clone(), pause.id().clone(), quit.id().clone());
    let menu_tx = tx.clone();
    let menu_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let msg = if event.id == open_id {
            Some(UiMsg::Show)
        } else if event.id == pause_id {
            Some(UiMsg::TogglePause)
        } else if event.id == quit_id {
            Some(UiMsg::Quit)
        } else {
            None
        };
        if let Some(msg) = msg {
            let _ = menu_tx.send(msg);
            menu_ctx.request_repaint();
        }
    })));
    let tray_ctx = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        // A double left click opens the window.
        if let TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = event {
            let _ = tx.send(UiMsg::Show);
            tray_ctx.request_repaint();
        }
    }));
    Some(Tray { _icon: icon, pause, paused })
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_messages(ctx);
        self.sync_settings(ctx);
        self.receive_updates(ctx);
        if let Some(tray) = &mut self.tray {
            let paused = self.core.paused();
            if tray.paused != paused {
                tray.paused = paused;
                tray.pause.set_text(if paused { "Resume monitoring" } else { "Pause monitoring" });
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.quit();
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.kit.begin_frame();
        if !self.styled {
            let hwnd = platform::main_hwnd();
            if hwnd != 0 {
                platform::hide_window_border(hwnd);
                platform::fill_client_area(hwnd);
                self.styled = true;
            }
        }
        if self.first_frame && self.start_minimized && !self.hidden {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        self.track_window(&ctx);
        self.first_frame = false;

        let full = ctx.content_rect();
        self.paint_background(ui, full);
        let sidebar_w = if self.s.sidebar_collapsed {
            64.0
        } else if full.width() <= 1240.0 {
            210.0
        } else {
            232.0
        };
        let top = Rect::from_min_max(full.min, Pos2::new(full.right(), full.top() + 58.0));
        let side = Rect::from_min_max(Pos2::new(full.left(), top.bottom()), Pos2::new(full.left() + sidebar_w, full.bottom()));
        let main = Rect::from_min_max(Pos2::new(side.right(), top.bottom()), full.max);

        self.sidebar(ui, side);
        self.main_area(ui, main);
        self.topbar(ui, top);
        self.overlays(ui, full);
        self.shortcuts(&ctx);
        self.resize_edges(ui, full);

        // Clock and animations.
        let now = ctx.input(|i| i.time);
        let mut next = Duration::from_millis(1000 - (now_ms() % 1000).max(0) as u64 + 5);
        // Pulse animations run at 15 fps while the window has focus and slow
        // down in the background to keep idle CPU use low.
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let (pulse, smooth) = if focused { (66, 33) } else { (200, 100) };
        if !self.core.paused() || self.view == View::Overview && self.has_lost_host() {
            next = next.min(Duration::from_millis(pulse));
        }
        if self.view == View::Overview && self.s.smooth_graphs && self.s.graph_enabled {
            next = next.min(Duration::from_millis(smooth));
        }
        if now - self.view_born < 0.3 || self.toasts.iter().any(|t| now - t.born < 0.3 || now - t.born > 4.5) {
            next = Duration::ZERO;
        }
        if !self.toasts.is_empty() {
            next = next.min(Duration::from_millis(100));
        }
        if next.is_zero() {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(next);
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = self.kit.pal.bg;
        [c.r, c.g, c.b, 1.0]
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if !self.exiting {
            self.exiting = true;
            if let Some(state) = self.current_state() {
                write_window_state(&state);
            }
            self.core.shutdown();
        }
    }
}

impl App {
    fn has_lost_host(&self) -> bool {
        let stats = self.core.stats.lock();
        self.s.hosts.iter().any(|h| h.enabled && stats.get(&h.id).map(|s| s.sent > 0 && !s.last_ok).unwrap_or(false))
    }

    /// The scrolling main column with the active view.
    fn main_area(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(rect);
        let mut area = egui::ScrollArea::vertical().id_salt("main-scroll").auto_shrink([false, false]);
        if self.scroll_reset {
            area = area.vertical_scroll_offset(0.0);
            self.scroll_reset = false;
        }
        let now = ctx.input(|i| i.time);
        let t = ((now - self.view_born) / 0.28).clamp(0.0, 1.0) as f32;
        let e = kit::ease(t);
        area.show(&mut child, |ui| {
            let origin = ui.max_rect().min;
            let width = ui.available_width();
            let narrow = ctx.content_rect().width() <= 1240.0;
            let (pad_x, pad_top, pad_bottom) = if narrow { (22.0, 22.0, 36.0) } else { (30.0, 26.0, 44.0) };
            let content = Rect::from_min_size(Pos2::new(origin.x + pad_x, origin.y + pad_top + 7.0 * (1.0 - e)), Vec2::new((width - pad_x * 2.0).max(200.0), 0.0));
            let mut view_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(origin, Vec2::new(width, 100000.0))));
            if e < 1.0 {
                view_ui.multiply_opacity(e);
            }
            let h = match self.view {
                View::Overview => self.overview(&mut view_ui, content),
                View::Targets => self.targets(&mut view_ui, content),
                View::Logging => self.logging(&mut view_ui, content),
                View::Settings => self.settings_view(&mut view_ui, content),
            };
            ui.allocate_rect(Rect::from_min_size(origin, Vec2::new(width, pad_top + h + pad_bottom)), Sense::hover());
        });
    }

    /// `.view-head`: title, subtitle and right-aligned actions. Returns the
    /// height including its 22 px bottom margin.
    fn view_head(&mut self, ui: &mut Ui, content: Rect, title: &str, sub: &str, actions_w: f32, max_sub: f32) -> f32 {
        let p = self.kit.pal.clone();
        let x = content.left();
        let y = content.top();
        let h1 = fl(Face::Display, W::S650, 25.0, -0.028);
        self.kit.text(ui, Pos2::new(x, y + 28.75 / 2.0), Align2::LEFT_CENTER, title, &h1, p.text);
        let sub_font = f(Face::Text, W::R400, 12.5);
        let wrap = (content.width() - actions_w - if actions_w > 0.0 { 20.0 } else { 0.0 }).min(max_sub);
        let sub_h = self.kit.para(ui, Pos2::new(x, y + 28.75 + 4.0), sub, &sub_font, p.muted, wrap, 1.45);
        let text_h = 28.75 + 4.0 + sub_h;
        let actions_h = if actions_w > 0.0 { 3.0 + 36.0 } else { 0.0 };
        text_h.max(actions_h) + 22.0
    }

    /// Lays out right-aligned `.btn`s; returns their rects (left to right).
    fn action_rects(&self, ui: &Ui, content: Rect, buttons: &[(Option<Icon>, &str)]) -> Vec<Rect> {
        let widths: Vec<f32> = buttons.iter().map(|(i, l)| self.kit.btn_width(ui, *i, l, false)).collect();
        let total: f32 = widths.iter().sum::<f32>() + 9.0 * (widths.len().saturating_sub(1)) as f32;
        let mut x = content.right() - total;
        let mut out = vec![];
        for w in widths {
            out.push(Rect::from_min_size(Pos2::new(x, content.top() + 3.0), Vec2::new(w, 36.0)));
            x += w + 9.0;
        }
        out
    }
}

pub fn lh(size: f32) -> f32 {
    size * 1.45
}
