//! The Settings view: sticky tab bar and the six panes.

use super::icons::Icon;
use super::kit::{f, fl, BtnKind, Font, Layer};
use super::theme::{Face, C, W, WHITE};
use super::views::auto_fit;
use super::{lh, palette_patch, App, ColorTarget, ConfirmAction, DotState, Pane};
use crate::core::Tone;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};

const LABEL: Font = f(Face::Text, W::S600, 12.0);
const DESC: Font = f(Face::Text, W::R400, 10.5);
/// A 12 px label sits in a 13 px line box (body font), so its line is ~19.5 px.
const LABEL_H: f32 = 19.5;

impl App {
    /* ------------------------------ row helpers ---------------------------- */

    /// `.setting-row`: divider, copy on the left and a control of `control`
    /// size on the right. Returns the control rect and the row height.
    pub(super) fn srow(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32, label: &str, desc: &str, desc_color: C, control: Vec2) -> (Rect, f32) {
        let p = self.kit.pal.clone();
        let avail = (x1 - x0 - control.x - 18.0).max(60.0);
        let wrap = avail.min(330.0);
        let desc_h = if desc.is_empty() { 0.0 } else { self.kit.para_height(ui, desc, &DESC, wrap, 1.45) };
        let copy_h = LABEL_H + if desc.is_empty() { 0.0 } else { 2.0 + desc_h };
        let inner = copy_h.max(control.y);
        let h = 1.0 + 11.0 + inner + 11.0;
        self.kit.hline(ui, x0, x1, y);
        let top = y + 1.0 + 11.0 + (inner - copy_h) / 2.0;
        self.kit.text_clip(ui, Pos2::new(x0, top + LABEL_H / 2.0), Align2::LEFT_CENTER, label, &LABEL, p.text, avail);
        if !desc.is_empty() {
            self.kit.para(ui, Pos2::new(x0, top + LABEL_H + 2.0), desc, &DESC, desc_color, wrap, 1.45);
        }
        let cy = y + 1.0 + 11.0 + inner / 2.0;
        (Rect::from_min_size(Pos2::new(x1 - control.x, cy - control.y / 2.0), control), h)
    }

    /// A setting row with a switch; returns (clicked, height).
    fn switch_row(&mut self, ui: &mut Ui, x0: f32, x1: f32, y: f32, id: &str, label: &str, desc: &str, on: bool) -> (bool, f32) {
        let dim = self.kit.pal.dim;
        let (r, h) = self.srow(ui, x0, x1, y, label, desc, dim, Vec2::new(40.0, 22.0));
        (self.kit.switch(ui, r, Id::new(id), on), h)
    }

    /// A setting row with a select; returns (picked value, height).
    fn select_row2(&mut self, ui: &mut Ui, x0: f32, x1: f32, y: f32, id: &str, label: &str, desc: &str, options: &[(&str, &str)], current: &str, enabled: bool) -> (Option<String>, f32) {
        let dim = self.kit.pal.dim;
        let w = self.kit.select_width(ui, options);
        let (r, h) = self.srow(ui, x0, x1, y, label, desc, dim, Vec2::new(w, 32.0));
        (self.kit.select(ui, r, Id::new(id), options, current, enabled), h)
    }

    /// `.panel-head` inside a settings pane; returns the height incl. margin.
    fn pane_head(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32, title: &str, hint: &str) -> f32 {
        let p = self.kit.pal.clone();
        let h2 = fl(Face::Display, W::S650, 13.0, 0.01);
        let h = lh(13.0);
        self.kit.text(ui, Pos2::new(x0, y + h / 2.0), Align2::LEFT_CENTER, title, &h2, p.text);
        if !hint.is_empty() {
            let hf = fl(Face::Text, W::B700, 9.5, 0.07);
            self.kit.text(ui, Pos2::new(x1, y + h / 2.0), Align2::RIGHT_CENTER, &hint.to_uppercase(), &hf, p.dim);
        }
        h + 6.0
    }

    fn note(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32, text: &str, font: &Font, color: C, line: f32) -> f32 {
        self.kit.para(ui, Pos2::new(x0, y), text, font, color, x1 - x0, line)
    }

    /// `.settings-points` list; returns its height (without the top margin).
    fn points(&mut self, ui: &Ui, x0: f32, x1: f32, y: f32, items: &[(&str, &str)]) -> f32 {
        let p = self.kit.pal.clone();
        let bf = f(Face::Text, W::B700, 11.5);
        let sf = f(Face::Text, W::R400, 10.5);
        let bgc = if p.light { C::rgba(15, 23, 42, 0.025) } else { C::rgba(0, 0, 0, 0.12) };
        let mut cy = y;
        for (i, (title, text)) in items.iter().enumerate() {
            if i > 0 {
                cy += 8.0;
            }
            let sh = self.kit.para_height(ui, text, &sf, x1 - x0 - 26.0, 1.5);
            let h = 1.0 + 10.0 + lh(11.5) + 2.0 + sh + 10.0 + 1.0;
            let r = Rect::from_min_max(Pos2::new(x0, cy), Pos2::new(x1, cy + h));
            self.kit.bg(ui, r, 9.0, &[Layer::Solid(bgc)], Some(p.stroke));
            self.kit.text(ui, Pos2::new(x0 + 13.0, cy + 11.0 + lh(11.5) / 2.0), Align2::LEFT_CENTER, title, &bf, p.text);
            self.kit.para(ui, Pos2::new(x0 + 13.0, cy + 11.0 + lh(11.5) + 2.0), text, &sf, p.dim, x1 - x0 - 26.0, 1.5);
            cy += h;
        }
        cy - y
    }

    /// Column rects for `.settings-columns` / `.web-grid`.
    fn columns(&self, ui: &Ui, c: Rect, min: f32) -> (usize, f32) {
        let one = ui.ctx().content_rect().width() <= 1140.0;
        let cols = if one { 1 } else { auto_fit(c.width(), min, 14.0, 2) };
        (cols, (c.width() - 14.0 * (cols - 1) as f32) / cols as f32)
    }

    /* ------------------------------- the view ------------------------------ */

    pub(super) fn settings_view(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        let ctx = ui.ctx().clone();
        let mut y = c.top()
            + self.view_head(
                ui,
                c,
                "Settings",
                "Probing, alerts, appearance, window behaviour and remote access — grouped so the important things stay easy to find.",
                0.0,
                760.0,
            );
        let tabs_top = y;
        let tabs_h = 1.0 + 5.0 + 8.0 + lh(12.0) + 8.0 + 5.0 + 1.0;
        y += tabs_h + 14.0;

        // Pane, with its `paneIn` animation.
        let now = ctx.input(|i| i.time);
        let t = super::kit::ease(((now - self.pane_born) / 0.22).clamp(0.0, 1.0) as f32);
        let pane_top = y + 5.0 * (1.0 - t);
        let mut pane_ui = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(Pos2::new(c.left() - 30.0, pane_top - 30.0), Vec2::new(c.width() + 60.0, 100000.0))));
        if t < 1.0 {
            pane_ui.multiply_opacity(t);
            ctx.request_repaint();
        }
        let pc = Rect::from_min_size(Pos2::new(c.left(), pane_top), Vec2::new(c.width(), 0.0));
        let h = match self.pane {
            Pane::Monitoring => self.pane_monitoring(&mut pane_ui, pc),
            Pane::Alerts => self.pane_alerts(&mut pane_ui, pc),
            Pane::Appearance => self.pane_appearance(&mut pane_ui, pc),
            Pane::Window => self.pane_window(&mut pane_ui, pc),
            Pane::Web => self.pane_web(&mut pane_ui, pc),
            Pane::About => self.pane_about(&mut pane_ui, pc),
        };
        y += h;

        // Sticky tab bar, drawn last so it stays on top.
        let sticky_top = tabs_top.max(ui.clip_rect().top());
        self.settings_tabs(ui, Rect::from_min_size(Pos2::new(c.left(), sticky_top), Vec2::new(c.width(), tabs_h)));
        y - c.top()
    }

    fn settings_tabs(&mut self, ui: &mut Ui, bar: Rect) {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        ui.painter().rect_filled(bar, 12.0, p.bg.fade(if p.light { 0.90 } else { 0.86 }).c32());
        ui.painter().rect_stroke(bar, 12.0, Stroke::new(1.0, p.stroke.c32()), egui::StrokeKind::Inside);
        // Swallow clicks on the bar background.
        let _ = ui.interact(bar, Id::new("settings-tabs-bg"), Sense::click());
        let tabs = [
            (Pane::Monitoring, Icon::TabMonitoring, "Monitoring"),
            (Pane::Alerts, Icon::TabAlerts, "Alerts"),
            (Pane::Appearance, Icon::TabAppearance, "Appearance"),
            (Pane::Window, Icon::TabWindow, "Window"),
            (Pane::Web, Icon::TabWeb, "Web access"),
            (Pane::About, Icon::TabAbout, "About"),
        ];
        let font = f(Face::Text, W::S600, 12.0);
        let mut x = bar.left() + 6.0;
        let top = bar.top() + 6.0;
        let th = 8.0 + lh(12.0) + 8.0;
        for (pane, icon, label) in tabs {
            let w = 14.0 + 14.0 + 7.0 + self.kit.width(ui, label, &font) + 14.0;
            let r = Rect::from_min_size(Pos2::new(x, top), Vec2::new(w, th));
            let id = Id::new(("settings-tab", label));
            let resp = ui.interact(r, id, Sense::click());
            let active = self.pane == pane;
            let hovered = resp.hovered();
            let color = if active {
                ui.painter().rect_filled(r, 8.0, p.accent_soft.c32());
                ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, p.accent.fade(0.24).c32()), egui::StrokeKind::Inside);
                p.accent_text
            } else if hovered {
                ui.painter().rect_filled(r, 8.0, p.muted.fade(0.10).c32());
                p.text
            } else {
                p.muted
            };
            self.kit.icon(ui, icon, Pos2::new(r.left() + 14.0 + 7.0, r.center().y), 14.0, 1.7, color);
            self.kit.text(ui, Pos2::new(r.left() + 14.0 + 14.0 + 7.0, r.center().y), Align2::LEFT_CENTER, label, &font, color);
            if hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !active {
                self.pane = pane;
                self.pane_born = ctx.input(|i| i.time);
                self.kit.open_select = None;
            }
            x += w + 4.0;
        }
    }

    /// Lays out two panels side by side (or stacked); each closure draws one
    /// panel at (x0, x1, top) and returns its height.
    fn two_panels(
        &mut self,
        ui: &mut Ui,
        c: Rect,
        min: f32,
        a: impl FnOnce(&mut App, &mut Ui, Rect) -> f32,
        b: impl FnOnce(&mut App, &mut Ui, Rect) -> f32,
    ) -> f32 {
        let (cols, w) = self.columns(ui, c, min);
        let ra = Rect::from_min_size(c.min, Vec2::new(w, 0.0));
        let ha = a(self, ui, ra);
        let rb = if cols == 1 {
            Rect::from_min_size(Pos2::new(c.left(), c.top() + ha + 14.0), Vec2::new(w, 0.0))
        } else {
            Rect::from_min_size(Pos2::new(c.left() + w + 14.0, c.top()), Vec2::new(w, 0.0))
        };
        let hb = b(self, ui, rb);
        if cols == 1 {
            ha + 14.0 + hb
        } else {
            ha.max(hb)
        }
    }

    /// Runs `body` inside a `.panel` (padding 18/20) whose height follows its content.
    fn panel_box(&mut self, ui: &mut Ui, r: Rect, layers: &[Layer], pad: (f32, f32), body: impl FnOnce(&mut App, &mut Ui, f32, f32, f32) -> f32) -> f32 {
        let slots = self.kit.reserve(ui);
        let (py, px) = pad;
        let x0 = r.left() + 1.0 + px;
        let x1 = r.right() - 1.0 - px;
        let top = r.top() + 1.0 + py;
        let h = body(self, ui, x0, x1, top);
        let total = 1.0 + py + h + py + 1.0;
        let rect = Rect::from_min_size(r.min, Vec2::new(r.width(), total));
        self.kit.panel_into(ui, slots, rect, layers);
        total
    }

    /* -------------------------------- panes -------------------------------- */

    fn pane_monitoring(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        self.two_panels(
            ui,
            c,
            390.0,
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let s = app.s.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Probing", "How targets are checked");
                    let (clicked, h) = app.switch_row(
                        ui,
                        x0,
                        x1,
                        y,
                        "set-smooth",
                        "Smooth graphs",
                        "When enabled, graphs sample every 1s and fill brief gaps with the last known latency so lines stay continuous (applies to main graph, target graphs, and web view).",
                        s.smooth_graphs,
                    );
                    if clicked {
                        let next = !s.smooth_graphs;
                        let interval = if next { 1000 } else { s.interval_ms };
                        app.push(json!({ "smoothGraphs": next, "intervalMs": interval }));
                    }
                    y += h;
                    {
                        let mut row_ui = ui.new_child(UiBuilder::new().max_rect(ui.max_rect()));
                        if s.smooth_graphs {
                            row_ui.multiply_opacity(0.55);
                        }
                        let current = if [500, 1000, 2000, 5000].contains(&s.interval_ms) { s.interval_ms.to_string() } else { "1000".into() };
                        let opts = [("500", "Every 0.5s"), ("1000", "Every 1s"), ("2000", "Every 2s"), ("5000", "Every 5s")];
                        let (v, h) = app.select_row2(&mut row_ui, x0, x1, y, "set-interval", "Fixed probe interval", "Used only when smooth graphs are off.", &opts, &current, !s.smooth_graphs);
                        if let Some(v) = v {
                            app.push(json!({ "intervalMs": v.parse::<i64>().unwrap_or(1000), "smoothGraphs": false }));
                        }
                        y += h;
                    }
                    let opts = [("1000", "1 second"), ("2000", "2 seconds"), ("3000", "3 seconds"), ("5000", "5 seconds")];
                    let (v, h) = app.select_row2(ui, x0, x1, y, "set-timeout", "Probe timeout", "A reply slower than this counts as loss.", &opts, &s.timeout_ms.to_string(), true);
                    if let Some(v) = v {
                        app.push(json!({ "timeoutMs": v.parse::<i64>().unwrap_or(2000) }));
                    }
                    y += h;
                    let (clicked, h) = app.switch_row(
                        ui,
                        x0,
                        x1,
                        y,
                        "set-precision",
                        "High-resolution TCP timing",
                        "Take three quick TCP samples and keep the fastest. This resolves sub-millisecond round trips. ICMP is limited by Windows to 1 ms.",
                        s.precision_mode,
                    );
                    if clicked {
                        app.push(json!({ "precisionMode": !s.precision_mode }));
                    }
                    y += h;
                    y - top
                })
            },
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let s = app.s.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Graphing", "Overview chart");
                    let (clicked, h) = app.switch_row(ui, x0, x1, y, "set-graph", "Real-time graph", "Draw the live chart on the overview. Disable for lowest CPU use.", s.graph_enabled);
                    if clicked {
                        app.push(json!({ "graphEnabled": !s.graph_enabled }));
                    }
                    y += h;
                    let opts = [("60", "1 minute"), ("300", "5 minutes"), ("900", "15 minutes"), ("3600", "1 hour")];
                    let (v, h) = app.select_row2(ui, x0, x1, y, "set-window", "Default window", "How much history the chart shows.", &opts, &s.graph_window_sec.to_string(), true);
                    if let Some(v) = v {
                        app.push(json!({ "graphWindowSec": v.parse::<i64>().unwrap_or(300) }));
                    }
                    y += h;
                    y - top
                })
            },
        )
    }

    fn pane_alerts(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        self.two_panels(
            ui,
            c,
            390.0,
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let s = app.s.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Alert rules", "Desktop toasts");
                    let (clicked, h) = app.switch_row(ui, x0, x1, y, "alerts-enabled", "Desktop alerts", "Show a toast when a target misbehaves.", s.alerts.enabled);
                    if clicked {
                        app.push(json!({ "alerts": { "enabled": !s.alerts.enabled } }));
                    }
                    y += h;
                    // Latency threshold: number input + unit.
                    let unit_font = f(Face::Text, W::S600, 11.0);
                    let unit_w = app.kit.width(ui, "ms", &unit_font);
                    let dim = app.kit.pal.dim;
                    let (r, h) = app.srow(ui, x0, x1, y, "Latency threshold", "Alert when a reply takes longer than this.", dim, Vec2::new(92.0 + 7.0 + unit_w, 32.0));
                    let input = Rect::from_min_size(r.min, Vec2::new(92.0, 32.0));
                    let mut text = app.alert_latency_edit.clone().unwrap_or_else(|| s.alerts.latency_ms.to_string());
                    let resp = app.kit.input(ui, input, Id::new("alert-latency"), &mut text, "", false, false);
                    if resp.changed() {
                        app.alert_latency_edit = Some(text.clone());
                    }
                    if resp.lost_focus() {
                        if let Some(edit) = app.alert_latency_edit.take() {
                            let mut value = edit.trim().parse::<f64>().unwrap_or(10.0);
                            if !value.is_finite() || value < 10.0 {
                                value = 10.0;
                            }
                            value = value.min(10000.0);
                            app.push(json!({ "alerts": { "latencyMs": value.round() as i64 } }));
                        }
                    }
                    app.kit.text(ui, Pos2::new(input.right() + 7.0, r.center().y), Align2::LEFT_CENTER, "ms", &unit_font, dim);
                    y += h;
                    let opts = [("1", "1 packet"), ("2", "2 packets"), ("3", "3 packets"), ("5", "5 packets")];
                    let (v, h) = app.select_row2(ui, x0, x1, y, "alert-loss", "Loss streak", "Alert after this many consecutive losses.", &opts, &s.alerts.loss_streak.to_string(), true);
                    if let Some(v) = v {
                        app.push(json!({ "alerts": { "lossStreak": v.parse::<i64>().unwrap_or(2) } }));
                    }
                    y += h;
                    y - top
                })
            },
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let muted = app.kit.pal.muted;
                    let mut y = top + app.pane_head(ui, x0, x1, top, "How alerts work", "");
                    y += 8.0;
                    y += app.note(
                        ui,
                        x0,
                        x1,
                        y,
                        "Alerts are evaluated after each probe and stay out of the way while you are watching the app.",
                        &f(Face::Text, W::R400, 11.5),
                        muted,
                        1.6,
                    );
                    y += 12.0;
                    y += app.points(
                        ui,
                        x0,
                        x1,
                        y,
                        &[
                            ("Latency", "A single reply above the threshold raises a warning."),
                            ("Packet loss", "The alert fires after the configured run of consecutive lost probes."),
                            ("Quiet while focused", "Toasts only appear when the app window is not in the foreground."),
                        ],
                    );
                    y - top
                })
            },
        )
    }

    fn pane_appearance(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        self.two_panels(
            ui,
            c,
            390.0,
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let s = app.s.clone();
                    let p = app.kit.pal.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Theme", "Dark, light or custom");
                    let labels = ["Dark", "Light"];
                    let w = app.kit.seg_width(ui, &labels, false);
                    let (r, h) = app.srow(ui, x0, x1, y, "Theme", "Follow your mood, not just the OS.", p.dim, Vec2::new(w, 34.0));
                    let active = if s.theme == "light" { 1 } else { 0 };
                    if let Some(i) = app.kit.segmented(ui, r, Id::new("theme-seg"), &labels, Some(active), false, false) {
                        if i != active {
                            app.push(json!({ "theme": if i == 1 { "light" } else { "dark" } }));
                        }
                    }
                    y += h;
                    let custom = crate::palette::custom_active(&s);
                    let (clicked, h) = app.switch_row(ui, x0, x1, y, "custom-palette", "Custom colours", "Recolour the entire app: accent, surfaces, text and status colours.", custom);
                    if clicked {
                        if custom {
                            let d = if s.theme == "light" { super::theme::DEFAULT_LIGHT } else { super::theme::DEFAULT_DARK };
                            app.push(palette_patch(&d.map(String::from), false));
                        } else {
                            let current = app.kit.pal.editable();
                            app.push(palette_patch(&current, true));
                        }
                    }
                    y += h;
                    if custom {
                        y += 4.0;
                        let names = ["Accent", "Background", "Surface", "Text", "Muted text", "Success", "Warning", "Danger"];
                        let palette = app.current_palette();
                        let cols = if ui.ctx().content_rect().width() <= 1240.0 { 2 } else { 4 };
                        let cw = (x1 - x0 - 8.0 * (cols - 1) as f32) / cols as f32;
                        let fh = 1.0 + 8.0 + lh(9.5) + 6.0 + 26.0 + 8.0 + 1.0;
                        let lf = fl(Face::Text, W::B750, 9.5, 0.07);
                        for (i, name) in names.iter().enumerate() {
                            let (row, col) = (i / cols, i % cols);
                            let r = Rect::from_min_size(Pos2::new(x0 + col as f32 * (cw + 8.0), y + row as f32 * (fh + 8.0)), Vec2::new(cw, fh));
                            let id = Id::new(("color-field", i));
                            let resp = ui.interact(r, id, Sense::click());
                            let hovered = resp.hovered();
                            ui.painter().rect_filled(r, 10.0, p.panel_solid.fade(0.55).c32());
                            ui.painter().rect_stroke(r, 10.0, Stroke::new(1.0, if hovered { p.stroke_strong } else { p.stroke }.c32()), egui::StrokeKind::Inside);
                            app.kit.text(ui, Pos2::new(r.left() + 9.0, r.top() + 9.0 + lh(9.5) / 2.0), Align2::LEFT_CENTER, &name.to_uppercase(), &lf, p.dim);
                            let sw = Rect::from_min_size(Pos2::new(r.left() + 9.0, r.top() + 9.0 + lh(9.5) + 6.0), Vec2::new(cw - 18.0, 26.0));
                            ui.painter().rect_filled(sw, 6.0, C::hex(&palette[i]).c32());
                            ui.painter().rect_stroke(sw, 6.0, Stroke::new(1.0, p.stroke_strong.c32()), egui::StrokeKind::Inside);
                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.on_hover_text(palette[i].clone()).clicked() {
                                app.pick_color(ColorTarget::Palette(i), palette[i].clone());
                            }
                        }
                        let rows = 8usize.div_ceil(cols);
                        y += rows as f32 * fh + (rows - 1) as f32 * 8.0;
                        y += 10.0;
                        let bw = app.kit.btn_width(ui, None, "Reset to theme", true);
                        let foot_h = 30.0;
                        let hint = f(Face::Text, W::M500, 11.5);
                        app.kit.para(ui, Pos2::new(x0, y + (foot_h - lh(11.5)) / 2.0), "Changes preview instantly and are saved automatically.", &hint, p.dim, (x1 - x0 - bw - 12.0).min(360.0), 1.45);
                        let br = Rect::from_min_size(Pos2::new(x1 - bw, y), Vec2::new(bw, 30.0));
                        if app.kit.btn(ui, br, Id::new("palette-reset"), BtnKind::Ghost, None, "Reset to theme", true, true).clicked() {
                            let d = if s.theme == "light" { super::theme::DEFAULT_LIGHT } else { super::theme::DEFAULT_DARK };
                            app.push(palette_patch(&d.map(String::from), false));
                        }
                        y += foot_h + 14.0;
                    }
                    y - top
                })
            },
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let s = app.s.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Layout", "Content density");
                    let (clicked, h) = app.switch_row(ui, x0, x1, y, "set-collapsed", "Collapse sidebar", "Turn the navigation into a slim icon rail and give the content more room.", s.sidebar_collapsed);
                    if clicked {
                        app.set_sidebar_collapsed(!s.sidebar_collapsed);
                    }
                    y += h;
                    let (clicked, h) = app.switch_row(ui, x0, x1, y, "set-tiles", "Summary cards", "Show the four overview tiles (WAN latency, loss, jitter, targets online).", s.show_tiles);
                    if clicked {
                        app.push(json!({ "showTiles": !s.show_tiles }));
                    }
                    y += h;
                    let (clicked, h) = app.switch_row(ui, x0, x1, y, "set-flat", "Flat look", "Turn off glows and shadows on cards, icons, buttons and graph lines for a plain, flat style.", s.flat_style);
                    if clicked {
                        app.push(json!({ "flatStyle": !s.flat_style }));
                    }
                    y += h;
                    y - top
                })
            },
        )
    }

    fn pane_window(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        self.two_panels(
            ui,
            c,
            390.0,
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let s = app.s.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Window behaviour", "Startup and visibility");
                    let rows = [
                        ("set-login", "Launch at Windows startup", "Start SiR Latency Monitor automatically when you sign in.", s.launch_at_login, "launchAtLogin"),
                        ("set-startmin", "Start minimized", "Open quietly without stealing focus when the app launches.", s.start_minimized, "startMinimized"),
                        ("set-tray", "Minimize to tray", "Keep the app running in the notification area when minimized.", s.minimize_to_tray, "minimizeToTray"),
                        ("set-ontop", "Always on top", "Keep the window above other apps while you monitor.", s.always_on_top, "alwaysOnTop"),
                    ];
                    for (id, label, desc, on, key) in rows {
                        let (clicked, h) = app.switch_row(ui, x0, x1, y, id, label, desc, on);
                        if clicked {
                            let mut patch = serde_json::Map::new();
                            patch.insert(key.into(), Value::Bool(!on));
                            app.push(Value::Object(patch));
                        }
                        y += h;
                    }
                    y - top
                })
            },
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let p = app.kit.pal.clone();
                    let ctx = ui.ctx().clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Session", "This run only");
                    let paused = app.core.paused();
                    let label = if paused { "Resume" } else { "Pause" };
                    let bw = app.kit.btn_width(ui, None, label, true);
                    let (r, h) = app.srow(ui, x0, x1, y, "Pause everything", "Stop sending probes without losing your session data.", p.dim, Vec2::new(bw, 30.0));
                    if app.kit.btn(ui, r, Id::new("pause-settings"), BtnKind::Ghost, None, label, true, true).clicked() {
                        app.core.toggle_pause();
                    }
                    y += h;
                    let bw = app.kit.btn_width(ui, None, "Reset session", true);
                    let (r, h) = app.srow(ui, x0, x1, y, "Session data", "Clear the chart and all statistics without touching logs.", p.dim, Vec2::new(bw, 30.0));
                    if app.kit.btn(ui, r, Id::new("reset-session"), BtnKind::DangerGhost, None, "Reset session", true, true).clicked() {
                        app.ask(
                            "Reset session?",
                            "This clears the latency chart and all statistics for every target. Log files on disk are untouched.".into(),
                            "Reset session",
                            true,
                            ConfirmAction::ResetSession,
                            &ctx,
                        );
                    }
                    y += h;
                    y += 10.0;
                    y += app.note(ui, x0, x1, y, "Pausing only stops new probes. Existing history and log files stay untouched.", &DESC, p.dim, 1.55);
                    y - top
                })
            },
        )
    }

    fn pane_web(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        let p = self.kit.pal.clone();
        let ctx = ui.ctx().clone();
        let s = self.s.clone();
        let info = self.core.web_info();
        let enabled = s.web.enabled;
        let running = info.get("running").and_then(Value::as_bool).unwrap_or(false);
        let error = info.get("error").and_then(Value::as_str).map(String::from);
        let wan = s.web.scope == "wan";

        // Hero
        let narrow = ctx.content_rect().width() <= 900.0;
        let layers = [
            Layer::Radial { rx: 520.0, ry: 220.0, x: 94.0, y: -15.0, color: p.accent.fade(0.12), stop: 0.7 },
            Layer::Linear(168.0, WHITE.alpha(0.04), WHITE.alpha(0.012)),
        ];
        let (state_text, state_c, state_bg, state_border) = if !enabled {
            ("OFF", p.dim, C::rgba(0, 0, 0, 0.16), p.stroke)
        } else if error.is_some() {
            ("ERROR", p.dim, C::rgba(0, 0, 0, 0.16), p.stroke)
        } else if running {
            if wan {
                ("WAN", p.amber, p.amber.fade(0.10), p.amber.fade(0.38))
            } else {
                ("LAN", p.green, p.green.fade(0.10), p.green.fade(0.35))
            }
        } else {
            ("STARTING", p.dim, C::rgba(0, 0, 0, 0.16), p.stroke)
        };
        let hero_h = self.panel_box(ui, c, &layers, (22.0, 24.0), |app, ui, x0, x1, top| {
            let sf = fl(Face::Text, W::B700, 10.5, 0.05);
            let sw_w = app.kit.width(ui, state_text, &sf) + 20.0 + 2.0;
            let control_w = sw_w + 14.0 + 48.0;
            let copy_w = if narrow { x1 - x0 } else { (x1 - x0 - control_w - 20.0).min(680.0) };
            let ef = fl(Face::Text, W::B750, 9.5, 0.1);
            let mut y = top;
            app.kit.text(ui, Pos2::new(x0, y + lh(9.5) / 2.0), Align2::LEFT_CENTER, "REMOTE MONITOR", &ef, p.dim);
            y += lh(9.5) + 4.0;
            let h2 = fl(Face::Display, W::S650, 18.0, -0.015);
            app.kit.text(ui, Pos2::new(x0, y + lh(18.0) / 2.0), Align2::LEFT_CENTER, "Live latency on your network", &h2, p.text);
            y += lh(18.0) + 6.0;
            y += app.kit.para(
                ui,
                Pos2::new(x0, y),
                "A read-only dashboard for your phone, tablet or another computer. It mirrors your targets and updates at your probe interval, without exposing settings or logs.",
                &f(Face::Text, W::R400, 11.5),
                p.muted,
                copy_w,
                1.6,
            );
            let copy_h = y - top;
            let (cy, total) = if narrow { (y + 20.0 + 13.0, copy_h + 20.0 + 26.0) } else { (top + copy_h / 2.0, copy_h) };
            let sw = Rect::from_min_size(Pos2::new(x1 - 48.0, cy - 13.0), Vec2::new(48.0, 26.0));
            let pill_x = if narrow { x0 } else { sw.left() - 14.0 - sw_w };
            let pill = Rect::from_min_size(Pos2::new(pill_x, cy - (lh(10.5) + 12.0) / 2.0), Vec2::new(sw_w, lh(10.5) + 12.0));
            ui.painter().rect_filled(pill, pill.height() / 2.0, state_bg.c32());
            ui.painter().rect_stroke(pill, pill.height() / 2.0, Stroke::new(1.0, state_border.c32()), egui::StrokeKind::Inside);
            app.kit.text(ui, pill.center(), Align2::CENTER_CENTER, state_text, &sf, state_c);
            if app.kit.switch(ui, sw, Id::new("web-enabled"), enabled) {
                if !enabled && wan {
                    app.ask(
                        "Expose SiR Latency Monitor to the wider network?",
                        "WAN scope lets devices outside your local network reach the dashboard if your firewall or router allows it. Keep the access link private.".into(),
                        "Enable WAN access",
                        true,
                        ConfirmAction::EnableWebWan,
                        &ctx,
                    );
                } else {
                    app.push(json!({ "web": { "enabled": !enabled } }));
                }
            }
            let _ = ui.interact(sw, Id::new("web-enabled-tip"), Sense::hover()).on_hover_text("Enable web access");
            total
        });
        let grid = Rect::from_min_size(Pos2::new(c.left(), c.top() + hero_h + 14.0), Vec2::new(c.width(), 0.0));
        let urls: Vec<(String, String)> = info
            .get("urls")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|u| (u.get("label").and_then(Value::as_str).unwrap_or("").to_string(), u.get("url").and_then(Value::as_str).unwrap_or("").to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let port_shown = info.get("port").and_then(Value::as_u64).unwrap_or(s.web.port as u64);
        let h = self.two_panels(
            ui,
            grid,
            360.0,
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let p = app.kit.pal.clone();
                    let ctx = ui.ctx().clone();
                    let s = app.s.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Access", "Who can connect");
                    let labels = ["LAN only", "Any network"];
                    let w = app.kit.seg_width(ui, &labels, false);
                    let (r, h) = app.srow(ui, x0, x1, y, "Scope", "LAN only is the safe default. Any network exposes the page to anything that can reach this computer.", p.dim, Vec2::new(w, 34.0));
                    let current = if s.web.scope == "wan" { 1 } else { 0 };
                    if let Some(i) = app.kit.segmented(ui, r, Id::new("web-scope"), &labels, Some(current), false, false) {
                        if i != current {
                            if i == 1 {
                                app.ask(
                                    "Expose SiR Latency Monitor to the wider network?",
                                    "WAN scope lets devices outside your local network reach the dashboard if your firewall or router allows it. Keep the access link private.".into(),
                                    "Use WAN scope",
                                    true,
                                    ConfirmAction::ScopeWan,
                                    &ctx,
                                );
                            } else {
                                app.push(json!({ "web": { "scope": "lan" } }));
                            }
                        }
                    }
                    y += h;
                    let (r, h) = app.srow(ui, x0, x1, y, "Port", "Choose a port between 1024 and 65535.", p.dim, Vec2::new(92.0, 32.0));
                    let port = if s.web.port == 0 { 8675 } else { s.web.port };
                    let mut text = app.web_port_edit.clone().unwrap_or_else(|| port.to_string());
                    let resp = app.kit.input(ui, r, Id::new("web-port"), &mut text, "", false, false);
                    if resp.changed() {
                        app.web_port_edit = Some(text.clone());
                    }
                    if resp.lost_focus() {
                        if let Some(edit) = app.web_port_edit.take() {
                            let value = edit.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(8675.0);
                            let value = value.round().clamp(1024.0, 65535.0) as u16;
                            app.push(json!({ "web": { "port": value } }));
                        }
                    }
                    y += h;
                    if s.web.enabled && s.web.scope == "wan" {
                        y += 14.0;
                        let text = "Anyone who can reach this computer and has the link can view your targets and latency. Keep the link private and use a firewall rule if you only need access from specific addresses.";
                        let th = app.kit.para_height(ui, text, &DESC, x1 - x0 - 30.0, 1.6);
                        let wh = 1.0 + 12.0 + lh(11.0) + 4.0 + th + 12.0 + 1.0;
                        let wr = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + wh));
                        ui.painter().rect_filled(wr, 10.0, p.red.fade(0.09).c32());
                        ui.painter().rect_stroke(wr, 10.0, Stroke::new(1.0, p.red.fade(0.32).c32()), egui::StrokeKind::Inside);
                        app.kit.text(ui, Pos2::new(x0 + 15.0, y + 13.0 + lh(11.0) / 2.0), Align2::LEFT_CENTER, "WAN access is enabled", &f(Face::Text, W::B700, 11.0), p.red);
                        app.kit.para(ui, Pos2::new(x0 + 15.0, y + 13.0 + lh(11.0) + 4.0), text, &DESC, p.muted, x1 - x0 - 30.0, 1.6);
                        y += wh;
                    }
                    y += 10.0;
                    y += app.note(ui, x0, x1, y, "Windows Firewall may ask for permission the first time you enable web access. Allow it only on networks you trust.", &DESC, p.dim, 1.55);
                    y - top
                })
            },
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let p = app.kit.pal.clone();
                    let ctx = ui.ctx().clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Connection", "Private access links");
                    // Status box
                    let (text, tc, dot) = if !enabled {
                        ("Web access is off.".to_string(), p.dim, DotState::Off)
                    } else if let Some(e) = &error {
                        (e.clone(), p.red, DotState::Err)
                    } else if running {
                        (format!("Serving on port {} · {} · read-only", port_shown, if wan { "any network" } else { "LAN only" }), p.green, DotState::On)
                    } else {
                        ("Starting web server…".to_string(), p.dim, DotState::Off)
                    };
                    y += 2.0;
                    let tw = x1 - x0 - 28.0 - 22.0;
                    let th = app.kit.para_height(ui, &text, &DESC, tw, 1.5);
                    let bh = 1.0 + 14.0 + lh(11.5) + 3.0 + th + 14.0 + 1.0;
                    let br = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + bh));
                    let bgc = if p.light { C::rgba(15, 23, 42, 0.03) } else { C::rgba(0, 0, 0, 0.16) };
                    app.kit.bg(ui, br, 10.0, &[Layer::Solid(bgc)], Some(p.stroke));
                    app.status_dot(ui, Pos2::new(x0 + 15.0 + 5.0, y + 15.0 + 4.0 + 5.0), dot);
                    let tx = x0 + 15.0 + 10.0 + 12.0;
                    app.kit.text(ui, Pos2::new(tx, y + 15.0 + lh(11.5) / 2.0), Align2::LEFT_CENTER, "Status", &f(Face::Text, W::S600, 11.5), p.text);
                    app.kit.para(ui, Pos2::new(tx, y + 15.0 + lh(11.5) + 3.0), &text, &DESC, tc, tw, 1.5);
                    y += bh;
                    // Links
                    y += 12.0;
                    if enabled && running && error.is_none() {
                        let lf = fl(Face::Text, W::B700, 10.0, 0.03);
                        let uf = f(Face::Mono, W::R400, 10.0);
                        for (i, (label, url)) in urls.iter().enumerate() {
                            if i > 0 {
                                y += 6.0;
                            }
                            let lh_ = 1.0 + 8.0 + lh(10.0) + 8.0 + 1.0;
                            let lr = Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + lh_));
                            let id = Id::new(("web-link", i));
                            let resp = ui.interact(lr, id, Sense::click());
                            let hovered = resp.hovered();
                            let (bg, border) = if hovered {
                                (p.accent.fade(0.08), p.accent.fade(0.42))
                            } else {
                                (if p.light { C::rgba(15, 23, 42, 0.03) } else { C::rgba(0, 0, 0, 0.14) }, p.stroke)
                            };
                            ui.painter().rect_filled(lr, 8.0, bg.c32());
                            ui.painter().rect_stroke(lr, 8.0, Stroke::new(1.0, border.c32()), egui::StrokeKind::Inside);
                            let lrect = app.kit.text(ui, Pos2::new(x0 + 11.0, lr.center().y), Align2::LEFT_CENTER, label, &lf, p.muted);
                            app.kit.text_clip(ui, Pos2::new(lrect.right() + 10.0, lr.center().y), Align2::LEFT_CENTER, url, &uf, p.dim, x1 - 11.0 - lrect.right() - 10.0);
                            if hovered {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.on_hover_text(format!("Copy {url}")).clicked() {
                                app.copy_web_link(Some(url.clone()), &ctx);
                            }
                            y += lh_;
                        }
                    }
                    // Actions
                    y += 14.0;
                    let ready = enabled && running;
                    let buttons = [("Copy link", ready), ("Open in browser", ready), ("New access key", enabled)];
                    let mut x = x0;
                    let mut row_y = y;
                    for (i, (label, on)) in buttons.iter().enumerate() {
                        let w = app.kit.btn_width(ui, None, label, true);
                        if x + w > x1 && x > x0 {
                            x = x0;
                            row_y += 30.0 + 7.0;
                        }
                        let r = Rect::from_min_size(Pos2::new(x, row_y), Vec2::new(w, 30.0));
                        if app.kit.btn(ui, r, Id::new(("web-action", i)), BtnKind::Ghost, None, label, true, *on).clicked() {
                            match i {
                                0 => app.copy_web_link(None, &ctx),
                                1 => app.open_web(&ctx),
                                _ => app.ask(
                                    "Create a new access key?",
                                    "Every existing web link stops working immediately. Devices using the dashboard will need the new link.".into(),
                                    "New access key",
                                    false,
                                    ConfirmAction::NewKey,
                                    &ctx,
                                ),
                            }
                        }
                        x += w + 7.0;
                    }
                    y = row_y + 30.0;
                    // Footnote with a bold phrase.
                    y += 10.0;
                    y += app.rich_note(
                        ui,
                        Pos2::new(x0, y),
                        x1 - x0,
                        &[
                            ("Each link contains a private access key. Treat it like a password; ", false),
                            ("New access key", true),
                            (" invalidates every old link immediately.", false),
                        ],
                    );
                    y - top
                })
            },
        );
        hero_h + 14.0 + h
    }

    /// `.footnote` with `<b>` parts.
    fn rich_note(&self, ui: &Ui, pos: Pos2, wrap: f32, parts: &[(&str, bool)]) -> f32 {
        let p = &self.kit.pal;
        let mut job = egui::text::LayoutJob::default();
        for (text, bold) in parts {
            job.append(
                text,
                0.0,
                egui::TextFormat {
                    font_id: super::theme::font(Face::Text, if *bold { W::B700 } else { W::R400 }, 10.5),
                    color: if *bold { p.muted } else { p.dim }.c32(),
                    line_height: Some((10.5f32 * 1.55).round()),
                    valign: egui::Align::Center,
                    ..Default::default()
                },
            );
        }
        job.wrap.max_width = wrap;
        let g = ui.painter().layout_job(job);
        let h = g.size().y;
        ui.painter().galley(pos, g, p.dim.c32());
        h
    }

    fn pane_about(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        let top_h = self.pane_about_top(ui, c);
        let r = Rect::from_min_size(Pos2::new(c.left(), c.top() + top_h + 14.0), Vec2::new(c.width(), 0.0));
        top_h + 14.0 + self.updates_panel(ui, r)
    }

    fn pane_about_top(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        self.two_panels(
            ui,
            c,
            390.0,
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let p = app.kit.pal.clone();
                    let mut y = top + app.pane_head(ui, x0, x1, top, "About SiR Latency Monitor", "");
                    y += 2.0;
                    let mark = Rect::from_min_size(Pos2::new(x0, y), Vec2::splat(38.0));
                    app.brand_mark(ui, mark, 12.0, 28.0);
                    let tx = mark.right() + 12.0;
                    app.kit.text(ui, Pos2::new(tx, y + lh(14.0) / 2.0), Align2::LEFT_CENTER, crate::core::APP_NAME, &f(Face::Text, W::S650, 14.0), p.text);
                    let ph = app.kit.para(ui, Pos2::new(tx, y + lh(14.0) + 2.0), "A focused latency monitor for your LAN and the wider internet.", &f(Face::Text, W::R400, 11.0), p.dim, x1 - tx, 1.5);
                    y += (lh(14.0) + 2.0 + ph).max(38.0) + 14.0;
                    y += 2.0;
                    let lines = [
                        ("Version", format!("v{}", app.core.version), p.text, false),
                        ("Computer", crate::core::hostname(), p.text, false),
                        ("Runtime", "Rust · native (egui)".to_string(), p.text, false),
                        ("Platform", format!("Windows · {}", if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" }), p.text, false),
                    ];
                    app.stat_lines(ui, x0, x1, y, &lines);
                    y += (8.0 + lh(11.5) + 8.0) * 4.0 + 3.0;
                    y - top
                })
            },
            |app, ui, r| {
                app.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
                    let muted = app.kit.pal.muted;
                    let mut y = top + app.pane_head(ui, x0, x1, top, "Local by design", "");
                    y += 8.0;
                    y += app.note(
                        ui,
                        x0,
                        x1,
                        y,
                        "SiR Latency Monitor runs entirely on this computer. Probing, history, alerts and logging never depend on a cloud service.",
                        &f(Face::Text, W::R400, 11.5),
                        muted,
                        1.6,
                    );
                    y += 12.0;
                    y += app.points(
                        ui,
                        x0,
                        x1,
                        y,
                        &[
                            ("No telemetry", "Nothing about you or your targets is sent anywhere. The only outside request is the optional update check against GitHub releases."),
                            ("Web access is opt-in", "It starts off, defaults to LAN only, and never exposes settings or logs."),
                            ("Your files stay yours", "Settings and optional logs live in your Windows user profile."),
                        ],
                    );
                    y - top
                })
            },
        )
    }

    /// Updates: the same flow as SiR System Monitor (check GitHub releases for
    /// `latest.yml`, download and verify the installer, then run it).
    fn updates_panel(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        self.panel_box(ui, r, &[], (18.0, 20.0), |app, ui, x0, x1, top| {
            let p = app.kit.pal.clone();
            let ctx = ui.ctx().clone();
            let mut y = top + app.pane_head(ui, x0, x1, top, "Updates", "GitHub releases");
            let auto = app.s.auto_check_for_updates;
            let (clicked, h) = app.switch_row(ui, x0, x1, y, "auto-update-check", "Check for updates on startup", "Looks for a newer release each time the app starts. Nothing is installed without you.", auto);
            if clicked {
                app.push(json!({ "autoCheckForUpdates": !auto }));
            }
            y += h;
            app.kit.hline(ui, x0, x1, y);
            y += 1.0 + 14.0;

            // Status line
            let current = env!("CARGO_PKG_VERSION");
            let checking = app.updates.checking();
            let available = app.updates.available().cloned();
            let (text, color) = if checking {
                ("Checking for updates…".to_string(), p.muted)
            } else {
                match &app.updates.status {
                    Some(Ok(_)) if available.is_some() => {
                        let v = available.as_ref().and_then(|s| s["latestVersion"].as_str()).unwrap_or("?");
                        (format!("Version {v} is available (you have {current})."), p.green)
                    }
                    Some(Ok(_)) => (format!("You're on the latest version ({current})."), p.muted),
                    Some(Err(e)) => (e.clone(), p.red),
                    None => ("Not checked yet.".to_string(), p.dim),
                }
            };
            y += app.note(ui, x0, x1, y, &text, &f(Face::Text, W::M500, 11.5), color, 1.5);

            // Download progress / result
            let size = available.as_ref().and_then(|s| s["size"].as_u64()).unwrap_or(0);
            let progress = match (app.updates.downloading(), &app.updates.installer) {
                (Some(bytes), _) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    Some(if size > 0 {
                        format!("Downloading… {:.0}% of {:.1} MB", bytes as f64 * 100.0 / size as f64, size as f64 / 1_048_576.0)
                    } else {
                        format!("Downloading… {:.1} MB", bytes as f64 / 1_048_576.0)
                    })
                }
                (None, Some(Ok(_))) => Some("The installer is downloaded and its checksum matches. Install and restart closes the app and opens the installer.".to_string()),
                (None, Some(Err(e))) => Some(e.clone()),
                _ => None,
            };
            if let Some(text) = progress {
                y += 6.0;
                y += app.note(ui, x0, x1, y, &text, &DESC, p.dim, 1.5);
            }

            // Buttons
            y += 14.0;
            let ready = matches!(app.updates.installer, Some(Ok(_)));
            let downloading = app.updates.downloading().is_some();
            let release_url = app.updates.release_url();
            let mut buttons: Vec<(&str, BtnKind, bool, u8)> = vec![("Check for updates", if available.is_some() { BtnKind::Ghost } else { BtnKind::Primary }, !checking && !downloading, 0)];
            if available.is_some() {
                buttons.push(("Download update", if ready { BtnKind::Ghost } else { BtnKind::Primary }, !downloading && !ready, 1));
                buttons.push(("Install and restart", BtnKind::Primary, ready, 2));
            }
            buttons.push(("Open release page", BtnKind::Ghost, release_url.is_some(), 3));
            let mut x = x0;
            let mut row_y = y;
            for (label, kind, on, action) in buttons {
                let w = app.kit.btn_width(ui, None, label, true);
                if x + w > x1 && x > x0 {
                    x = x0;
                    row_y += 30.0 + 7.0;
                }
                let br = Rect::from_min_size(Pos2::new(x, row_y), Vec2::new(w, 30.0));
                if app.kit.btn(ui, br, Id::new(("update-action", action)), kind, None, label, true, on).clicked() {
                    match action {
                        0 => app.start_update_check(&ctx, false),
                        1 => app.start_update_download(&ctx),
                        2 => app.install_update(&ctx),
                        _ => {
                            if let Some(url) = &release_url {
                                let _ = open::that_detached(url);
                            }
                        }
                    }
                }
                x += w + 7.0;
            }
            row_y + 30.0 - top
        })
    }
}

#[allow(dead_code)]
fn _tone(_: Tone) {}