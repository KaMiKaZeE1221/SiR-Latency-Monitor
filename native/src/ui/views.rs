//! Overview, Targets and Logging views.

use super::chart::{self, ChartInput};
use super::fmt;
use super::icons::Icon;
use super::kit::{f, fl, BtnKind, Layer};
use super::theme::{Face, C, W, WHITE};
use super::{lh, App};
use crate::core::now_ms;
use crate::model::Stats;
use crate::settings_model::Host;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Shape, Stroke, Ui, UiBuilder, Vec2};
use serde_json::json;

/// Grid columns for `repeat(auto-fit, minmax(min, 1fr))` with `n` items.
pub(super) fn auto_fit(width: f32, min: f32, gap: f32, n: usize) -> usize {
    let fit = ((width + gap) / (min + gap)).floor().max(1.0) as usize;
    fit.min(n.max(1))
}

/// Dashed rounded rectangle (`border: 1px dashed`).
pub(super) fn dashed_rect(painter: &egui::Painter, rect: Rect, radius: f32, color: C) {
    let mut pts = vec![];
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (Pos2::new(rect.right() - r, rect.top() + r), -90.0f32),
        (Pos2::new(rect.right() - r, rect.bottom() - r), 0.0),
        (Pos2::new(rect.left() + r, rect.bottom() - r), 90.0),
        (Pos2::new(rect.left() + r, rect.top() + r), 180.0),
    ];
    pts.push(Pos2::new(rect.left() + r, rect.top()));
    for (c, start) in corners {
        for i in 0..=6 {
            let a = (start + i as f32 * 15.0).to_radians();
            pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    pts.push(Pos2::new(rect.left() + r, rect.top()));
    let shrink: Vec<Pos2> = pts.iter().map(|p| *p + (rect.center() - *p).normalized() * 0.5).collect();
    painter.extend(Shape::dashed_line(&shrink, Stroke::new(1.0, color.c32()), 3.0, 3.0));
}

/// Window statistics for one host (`windowStatsForHost`).
struct WinStats {
    avg: Option<f64>,
    jitter: Option<f64>,
    loss: f64,
    sent: u64,
}

fn window_stats(points: Option<&std::collections::VecDeque<crate::model::HistoryPoint>>, window_sec: i64) -> WinStats {
    let empty = std::collections::VecDeque::new();
    let points = points.unwrap_or(&empty);
    let t_max = points.back().map(|p| p.0).unwrap_or_else(now_ms);
    let t_min = t_max - window_sec.max(1) * 1000;
    let (mut sum, mut count, mut sent, mut lost) = (0.0, 0u64, 0u64, 0u64);
    let (mut prev, mut jit_sum, mut jit_count): (Option<f64>, f64, u64) = (None, 0.0, 0);
    for p in points.iter().filter(|p| p.0 >= t_min) {
        sent += 1;
        match (p.2 == 1, p.1) {
            (true, Some(v)) => {
                sum += v;
                count += 1;
                if let Some(pv) = prev {
                    jit_sum += (v - pv).abs();
                    jit_count += 1;
                }
                prev = Some(v);
            }
            _ => {
                lost += 1;
                prev = None;
            }
        }
    }
    WinStats {
        avg: if count > 0 { Some(sum / count as f64) } else { None },
        jitter: if jit_count > 0 { Some(jit_sum / jit_count as f64) } else { None },
        loss: if sent > 0 { lost as f64 / sent as f64 * 100.0 } else { 0.0 },
        sent,
    }
}

fn host_c(host: &Host) -> C {
    C::hex(&host.color)
}

impl App {
    /* ------------------------------ overview ----------------------------- */

    pub(super) fn overview(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let paused = self.core.paused();
        let enabled_count = self.s.hosts.iter().filter(|h| h.enabled).count();
        let interval = fmt::fmt_interval(self.s.interval_ms);
        let sub = if paused {
            format!("Monitoring paused · every {interval}")
        } else {
            format!("Monitoring {} {} · every {}", enabled_count, if enabled_count == 1 { "target" } else { "targets" }, interval)
        };
        let show_tiles = self.s.show_tiles;
        let buttons = [
            (Some(if show_tiles { Icon::EyeOff } else { Icon::Eye }), if show_tiles { "Hide summary" } else { "Show summary" }),
            (Some(if paused { Icon::Play } else { Icon::Pause }), if paused { "Resume" } else { "Pause" }),
            (Some(Icon::Plus), "Add target"),
        ];
        let rects = self.action_rects(ui, c, &buttons);
        let actions_w = rects.last().map(|r| r.right()).unwrap_or(c.right()) - rects.first().map(|r| r.left()).unwrap_or(c.right());
        let mut y = c.top() + self.view_head(ui, c, "Overview", &sub, actions_w, f32::INFINITY);
        let r = self.kit.btn(ui, rects[0], Id::new("ov-tiles"), BtnKind::Ghost, buttons[0].0, buttons[0].1, false, true);
        if r.on_hover_text(if show_tiles { "Hide summary cards" } else { "Show summary cards" }).clicked() {
            self.push(json!({ "showTiles": !show_tiles }));
        }
        if self.kit.btn(ui, rects[1], Id::new("ov-pause"), BtnKind::Ghost, buttons[1].0, buttons[1].1, false, true).clicked() {
            self.core.toggle_pause();
        }
        if self.kit.btn(ui, rects[2], Id::new("ov-add"), BtnKind::Primary, buttons[2].0, buttons[2].1, false, true).clicked() {
            self.open_host_modal(None, &ctx);
        }

        let stats = self.core.stats.lock().clone();
        if show_tiles {
            y += self.tiles(ui, c, y) + 26.0;
        }
        y += self.graph_panel(ui, c, y, &stats);

        // Section head
        y += 24.0;
        let h2 = fl(Face::Display, W::S650, 15.0, -0.01);
        let hint = f(Face::Text, W::M500, 11.5);
        let head_cy = y + lh(15.0) / 2.0;
        let title = self.kit.text(ui, Pos2::new(c.left() + 2.0, head_cy), Align2::LEFT_CENTER, "Targets", &h2, p.text);
        let base = title.top() + self.kit.ascent(ui, &h2);
        let hint_text = format!("{} of {} active · every {}", enabled_count, self.s.hosts.len(), interval);
        let hw = self.kit.width(ui, &hint_text, &hint);
        self.kit.text_baseline(ui, c.right() - 2.0 - hw, base, &hint_text, &hint, p.dim);
        y += lh(15.0) + 13.0;

        y += self.host_grid(ui, c, y, &stats) + 26.0;
        y - c.top()
    }

    fn tiles(&mut self, ui: &mut Ui, c: Rect, top: f32) -> f32 {
        let p = self.kit.pal.clone();
        let agg = self.aggregate();
        let tone_c = |t: &str| match t {
            "good" => p.green,
            "warn" => p.amber,
            "bad" => p.red,
            "idle" => p.dim,
            _ => p.text,
        };
        let wan_tone = match agg.wan {
            None => "idle",
            Some(v) if v <= 30.0 => "good",
            Some(v) if v <= 80.0 => "warn",
            _ => "bad",
        };
        let loss_tone = if agg.loss <= 0.05 { "good" } else if agg.loss < 2.0 { "warn" } else { "bad" };
        let jit_tone = match agg.jitter {
            None => "idle",
            Some(v) if v <= 5.0 => "good",
            Some(v) if v <= 25.0 => "warn",
            _ => "bad",
        };
        let online_tone = if agg.total == 0 {
            "idle"
        } else if agg.online == agg.total {
            "good"
        } else if agg.online == 0 {
            "bad"
        } else {
            "warn"
        };
        let tiles = [
            (
                "WAN LATENCY",
                Icon::TileWan,
                agg.wan.map(|v| fmt::fmt_ms(Some(v))).unwrap_or_else(|| "—".into()),
                "ms".to_string(),
                wan_tone,
                if agg.wan_count > 0 {
                    format!("across {} WAN target{}", agg.wan_count, if agg.wan_count == 1 { "" } else { "s" })
                } else {
                    "no WAN replies yet".into()
                },
            ),
            (
                "PACKET LOSS",
                Icon::TileLoss,
                fmt::to_fixed(agg.loss, 1),
                "%".into(),
                loss_tone,
                if agg.probes > 0 { format!("{} probes this session", fmt::group(agg.probes)) } else { "session average".into() },
            ),
            (
                "JITTER",
                Icon::TileJitter,
                agg.jitter.map(|v| fmt::fmt_ms(Some(v))).unwrap_or_else(|| "—".into()),
                "ms".into(),
                jit_tone,
                if agg.jitter_count > 0 { "mean variation, WAN targets".into() } else { "waiting for samples".into() },
            ),
            (
                "TARGETS ONLINE",
                Icon::TileOnline,
                agg.online.to_string(),
                format!("/ {}", agg.total),
                online_tone,
                if agg.total == 0 {
                    "no targets enabled".into()
                } else if agg.online == agg.total {
                    "all targets responding".into()
                } else {
                    format!("{} not responding", agg.total - agg.online)
                },
            ),
        ];
        let cols = auto_fit(c.width(), 190.0, 13.0, 4);
        let col_w = (c.width() - 13.0 * (cols - 1) as f32) / cols as f32;
        let tile_h = 112.0;
        let rows = 4usize.div_ceil(cols);
        for (i, (label, icon, value, unit, tone, sub)) in tiles.into_iter().enumerate() {
            let (row, col) = (i / cols, i % cols);
            let mut r = Rect::from_min_size(Pos2::new(c.left() + col as f32 * (col_w + 13.0), top + row as f32 * (tile_h + 13.0)), Vec2::new(col_w, tile_h));
            let id = Id::new(("tile", i));
            let hovered = ui.rect_contains_pointer(r);
            let t = ui.ctx().animate_bool_with_time(id, hovered, 0.2);
            r = r.translate(Vec2::new(0.0, -t));
            self.kit.shadow_soft(ui.painter(), r, 16.0);
            let (w, h) = (r.width(), r.height());
            let layers = [
                Layer::Radial { rx: 65.0 * std::f32::consts::SQRT_2, ry: 65.0 * std::f32::consts::SQRT_2, x: (w - 35.0) / w * 100.0, y: (h - 5.0) / h * 100.0, color: p.accent.fade(0.09), stop: 0.65 },
                Layer::Radial { rx: 340.0, ry: 170.0, x: 100.0, y: 0.0, color: p.accent.fade(0.075), stop: 0.7 },
                Layer::Linear(165.0, WHITE.alpha(0.046), WHITE.alpha(0.012)),
            ];
            self.kit.bg(ui, r, 16.0, &layers, Some(p.stroke.lerp(p.stroke_strong, t)));
            let x0 = r.left() + 18.0;
            let x1 = r.right() - 18.0;
            let lf = fl(Face::Text, W::S650, 11.0, 0.055);
            self.kit.text(ui, Pos2::new(x0, r.top() + 24.0), Align2::LEFT_CENTER, label, &lf, p.dim);
            self.kit.icon(ui, icon, Pos2::new(x1 - 8.0, r.top() + 24.0), 16.0, 1.6, p.muted.alpha(0.8));
            let vf = fl(Face::Display, W::S650, 31.0, -0.04);
            let vr = self.kit.text(ui, Pos2::new(x0, r.top() + 1.0 + 15.0 + 16.0 + 11.0 + 15.5), Align2::LEFT_CENTER, &value, &vf, tone_c(tone));
            let base = vr.top() + self.kit.ascent(ui, &vf);
            let uf = f(Face::Text, W::S600, 11.5);
            self.kit.text_baseline(ui, vr.right() + 5.0, base, &unit, &uf, p.dim);
            let sf = f(Face::Text, W::R400, 11.0);
            self.kit.text_clip(ui, Pos2::new(x0, r.top() + 1.0 + 15.0 + 16.0 + 11.0 + 31.0 + 7.0 + 8.0), Align2::LEFT_CENTER, &sub, &sf, p.dim, x1 - x0);
            if t > 0.0 && t < 1.0 {
                ui.ctx().request_repaint();
            }
        }
        rows as f32 * tile_h + (rows - 1) as f32 * 13.0
    }

    fn graph_panel(&mut self, ui: &mut Ui, c: Rect, top: f32, stats: &std::collections::HashMap<String, Stats>) -> f32 {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let inner_l = c.left() + 1.0 + 18.0;
        let inner_r = c.right() - 1.0 - 18.0;
        let head_top = top + 1.0 + 16.0;
        let head_cy = head_top + 15.5;

        // Legend layout first (its height decides the panel height).
        let chip_font = f(Face::Text, W::S600, 11.0);
        let val_font = f(Face::Text, W::S650, 11.0);
        let mut chips = vec![];
        let (mut x, mut row) = (inner_l, 0usize);
        for host in &self.s.hosts {
            let st = stats.get(&host.id);
            let value = if !host.enabled {
                "paused".to_string()
            } else {
                match st {
                    None => "—".to_string(),
                    Some(s) if s.sent == 0 => "—".to_string(),
                    Some(s) if !s.last_ok => "lost".to_string(),
                    Some(s) => s.last.map(|v| format!("{} ms", fmt::fmt_ms(Some(v)))).unwrap_or_else(|| "—".into()),
                }
            };
            let w = 1.0 + 9.0 + 7.0 + 7.0 + self.kit.width(ui, &host.label, &chip_font) + 7.0 + self.kit.width(ui, &value, &val_font) + 9.0 + 1.0;
            if x + w > inner_r + 0.5 && x > inner_l {
                x = inner_l;
                row += 1;
            }
            chips.push((host.clone(), value, x, row, w));
            x += w + 5.0;
        }
        let legend_rows = if chips.is_empty() { 1 } else { row + 1 };
        let legend_top = head_top + 31.0 + 10.0 + 1.0;
        let legend_h = (legend_rows as f32 * 25.0 + (legend_rows - 1) as f32 * 5.0).max(25.0);
        let screen_h = ctx.content_rect().height();
        let chart_h = (screen_h * 0.36).clamp(300.0, 520.0);
        let chart_top = legend_top + legend_h + 7.0;
        let bottom = chart_top + chart_h + 10.0 + 1.0;
        let panel = Rect::from_min_max(Pos2::new(c.left(), top), Pos2::new(c.right(), bottom));
        self.kit.panel(ui, panel);

        // Head
        let h2 = fl(Face::Display, W::S650, 14.5, -0.01);
        let tr = self.kit.text(ui, Pos2::new(inner_l, head_cy), Align2::LEFT_CENTER, "Live latency", &h2, p.text);
        let base = tr.top() + self.kit.ascent(ui, &h2);
        let hint = f(Face::Text, W::M500, 11.5);
        self.kit.text_baseline(ui, tr.right() + 10.0, base, &format!("Last {}", fmt::window_label(self.s.graph_window_sec)), &hint, p.dim);

        let sw = Rect::from_min_size(Pos2::new(inner_r - 40.0, head_cy - 11.0), Vec2::new(40.0, 22.0));
        if self.kit.switch(ui, sw, Id::new("toggle-graph"), self.s.graph_enabled) {
            self.push(json!({ "graphEnabled": !self.s.graph_enabled }));
        }
        let labels = ["1m", "5m", "15m", "1h"];
        let secs = [60, 300, 900, 3600];
        let seg_w = self.kit.seg_width(ui, &labels, true);
        let seg = Rect::from_min_size(Pos2::new(sw.left() - 13.0 - seg_w, head_cy - 15.5), Vec2::new(seg_w, 31.0));
        let active = secs.iter().position(|s| *s == self.s.graph_window_sec);
        if let Some(i) = self.kit.segmented(ui, seg, Id::new("window-seg"), &labels, active, true, false) {
            self.push(json!({ "graphWindowSec": secs[i] }));
        }

        // Legend
        for (host, value, x, row, w) in chips {
            let r = Rect::from_min_size(Pos2::new(x, legend_top + row as f32 * 30.0), Vec2::new(w, 25.0));
            let id = Id::new(("legend", &host.id));
            let resp = ui.interact(r, id, Sense::click());
            let visible = self.chart_visible.contains(&host.id);
            let opacity = if !host.enabled { 0.3 } else if !visible { 0.34 } else { 1.0 };
            let mut cui = ui.new_child(UiBuilder::new().max_rect(r));
            cui.multiply_opacity(opacity);
            let hovered = resp.hovered();
            cui.painter().rect_filled(r, 8.0, p.muted.fade(if hovered { 0.10 } else { 0.065 }).c32());
            if hovered {
                cui.painter().rect_stroke(r, 8.0, Stroke::new(1.0, p.stroke_strong.c32()), egui::StrokeKind::Inside);
            }
            let hc = host_c(&host);
            let dot = Rect::from_center_size(Pos2::new(r.left() + 10.0 + 3.5, r.center().y), Vec2::splat(7.0));
            self.kit.shadow(cui.painter(), dot, 2.0, 0.0, 8.0, 0.0, hc.fade(0.6));
            cui.painter().rect_filled(dot, 2.0, hc.c32());
            let lr = self.kit.text(&cui, Pos2::new(dot.right() + 7.0, r.center().y), Align2::LEFT_CENTER, &host.label, &chip_font, p.muted);
            let vcol = if visible { p.text } else { p.muted };
            self.kit.text(&cui, Pos2::new(lr.right() + 7.0, r.center().y), Align2::LEFT_CENTER, &value, &val_font, vcol);
            if hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.on_hover_text(format!("Show or hide {}", host.label)).clicked() {
                if !self.chart_visible.remove(&host.id) {
                    self.chart_visible.insert(host.id.clone());
                }
            }
        }

        // Chart
        let chart_rect = Rect::from_min_max(Pos2::new(inner_l - 4.0, chart_top), Pos2::new(inner_r + 4.0, chart_top + chart_h));
        if self.s.graph_enabled {
            let graph_now = self.graph_now();
            let history = self.core.history.lock();
            let input = ChartInput {
                hosts: &self.s.hosts,
                history: &history,
                window_sec: self.s.graph_window_sec,
                visible: &self.chart_visible,
                smooth: self.s.smooth_graphs,
                now: graph_now,
            };
            chart::draw_chart(&mut self.kit, ui, chart_rect, &input);
        } else {
            let r = chart_rect;
            self.kit.bg(ui, r, 12.0, &[Layer::Linear(180.0, p.muted.fade(0.035), p.muted.fade(0.015))], None);
            dashed_rect(ui.painter(), r, 12.0, p.stroke);
            let span_font = f(Face::Text, W::R400, 11.0);
            let msg = "Turn it back on to keep CPU usage low while logging.";
            let span_h = self.kit.para_height(ui, msg, &span_font, 320.0, 1.5);
            let total = 38.0 + 3.0 + 5.0 + lh(12.5) + 5.0 + span_h + 5.0 + 6.0 + 30.0;
            let mut cy = r.center().y - total / 2.0;
            let icon_box = Rect::from_min_size(Pos2::new(r.center().x - 19.0, cy), Vec2::splat(38.0));
            ui.painter().rect_filled(icon_box, 12.0, p.muted.fade(0.08).c32());
            self.kit.icon(ui, Icon::ChartOff, icon_box.center(), 20.0, 1.6, p.dim);
            cy += 38.0 + 3.0 + 5.0;
            let pf = f(Face::Text, W::S650, 12.5);
            self.kit.text(ui, Pos2::new(r.center().x, cy + lh(12.5) / 2.0), Align2::CENTER_CENTER, "Real-time graphing is off", &pf, p.text);
            cy += lh(12.5) + 5.0;
            let g = self.kit.para_galley(ui, msg, &span_font, p.dim, 320.0, 1.5);
            let gw = g.size().x;
            let lines: Vec<String> = g.rows.iter().map(|r| r.row.glyphs.iter().map(|gl| gl.chr).collect::<String>()).collect();
            let _ = gw;
            for (i, line) in lines.iter().enumerate() {
                self.kit.text(ui, Pos2::new(r.center().x, cy + i as f32 * 16.5 + 8.25), Align2::CENTER_CENTER, line.trim(), &span_font, p.dim);
            }
            cy += span_h + 5.0 + 6.0;
            let bw = self.kit.btn_width(ui, None, "Enable graph", true);
            let br = Rect::from_min_size(Pos2::new(r.center().x - bw / 2.0, cy), Vec2::new(bw, 30.0));
            if self.kit.btn(ui, br, Id::new("enable-graph"), BtnKind::Ghost, None, "Enable graph", true, true).clicked() {
                self.push(json!({ "graphEnabled": true }));
            }
        }
        bottom - top
    }

    fn host_grid(&mut self, ui: &mut Ui, c: Rect, top: f32, stats: &std::collections::HashMap<String, Stats>) -> f32 {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let hosts = self.s.hosts.clone();
        if hosts.is_empty() {
            let h = 38.0 * 2.0 + lh(12.0) + 11.0 + 30.0 + 2.0;
            let r = Rect::from_min_size(Pos2::new(c.left(), top), Vec2::new(c.width(), h));
            ui.painter().rect_filled(r, 16.0, p.muted.fade(0.03).c32());
            dashed_rect(ui.painter(), r, 16.0, p.stroke_strong);
            let tf = f(Face::Text, W::R400, 12.0);
            self.kit.text(ui, Pos2::new(r.center().x, r.top() + 39.0 + lh(12.0) / 2.0), Align2::CENTER_CENTER, "No targets are being monitored yet.", &tf, p.muted);
            let bw = self.kit.btn_width(ui, None, "Add a target", true);
            let br = Rect::from_min_size(Pos2::new(r.center().x - bw / 2.0, r.top() + 39.0 + lh(12.0) + 11.0), Vec2::new(bw, 30.0));
            if self.kit.btn(ui, br, Id::new("empty-add"), BtnKind::Primary, None, "Add a target", true, true).clicked() {
                self.open_host_modal(None, &ctx);
            }
            return h;
        }
        let cols = auto_fit(c.width(), 300.0, 13.0, hosts.len());
        let col_w = (c.width() - 13.0 * (cols - 1) as f32) / cols as f32;
        let card_h = 1.0 + 15.0 + 35.1 + 13.0 + 36.0 + 7.0 + 44.0 + 5.0 + 1.0 + 9.0 + 13.05 + 2.0 + 17.4 + 13.0 + 1.0;
        let rows = hosts.len().div_ceil(cols);
        let paused = self.core.paused();
        let core = self.core.clone();
        let spark_now = self.graph_now();
        let history = core.history.lock();
        let now = now_ms();
        let time = ctx.input(|i| i.time);
        let mut action: Option<(u8, Host)> = None;

        // Drag to reorder: the dragged card follows the pointer, the others
        // make room live, and the new order is saved on release.
        let slot_rect = |slot: usize| {
            Rect::from_min_size(Pos2::new(c.left() + (slot % cols) as f32 * (col_w + 13.0), top + (slot / cols) as f32 * (card_h + 13.0)), Vec2::new(col_w, card_h))
        };
        if self.card_drag.is_some() && !ctx.input(|i| i.pointer.any_down()) && !hosts.iter().any(|h| Some(&h.id) == self.card_drag.as_ref().map(|d| &d.0)) {
            self.card_drag = None;
        }
        let pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let mut order: Vec<usize> = (0..hosts.len()).collect();
        let mut float_rect: Option<Rect> = None;
        let dragging_id = self.card_drag.as_ref().map(|d| d.0.clone());
        if let (Some((drag_id, grab)), Some(pos)) = (self.card_drag.clone(), pointer) {
            if let Some(from) = hosts.iter().position(|h| h.id == drag_id) {
                let center = pos - grab + Vec2::new(col_w / 2.0, card_h / 2.0);
                let col = (((center.x - c.left()) / (col_w + 13.0)).floor().max(0.0) as usize).min(cols - 1);
                let row = ((center.y - top) / (card_h + 13.0)).floor().max(0.0) as usize;
                let to = (row * cols + col).min(hosts.len() - 1);
                let idx = order.remove(from);
                order.insert(to, idx);
                float_rect = Some(Rect::from_min_size(pos - grab, Vec2::new(col_w, card_h)));
                // Scroll when the card is held near the top or bottom edge.
                let view = ui.clip_rect();
                if pos.y > view.bottom() - 48.0 {
                    ui.scroll_with_delta(Vec2::new(0.0, -10.0));
                } else if pos.y < view.top() + 48.0 {
                    ui.scroll_with_delta(Vec2::new(0.0, 10.0));
                }
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                ctx.request_repaint();
            }
        }
        // Slots in display order; the dragged card is drawn last, on top.
        let mut draw: Vec<(usize, usize)> = order.iter().copied().enumerate().collect();
        if let Some(k) = draw.iter().position(|(_, i)| Some(&hosts[*i].id) == dragging_id.as_ref()) {
            let dragged = draw.remove(k);
            draw.push(dragged);
        }
        let mut dropped: Option<(String, usize)> = None;
        for (slot, i) in draw {
            let host = &hosts[i];
            let is_dragged = Some(&host.id) == dragging_id.as_ref();
            let base = if is_dragged { float_rect.unwrap_or_else(|| slot_rect(slot)) } else { slot_rect(slot) };
            let id = Id::new(("card", &host.id));
            if is_dragged {
                let hole = slot_rect(slot);
                ui.painter().rect_filled(hole, 16.0, p.muted.fade(0.03).c32());
                dashed_rect(ui.painter(), hole, 16.0, p.stroke_strong);
            }
            let drag = ui.interact(base, id.with("drag"), Sense::drag());
            if drag.drag_started() {
                if let Some(pos) = drag.interact_pointer_pos() {
                    self.card_drag = Some((host.id.clone(), pos - base.min));
                }
            }
            if drag.drag_stopped() && is_dragged {
                dropped = Some((host.id.clone(), slot));
            }
            if dragging_id.is_none() && drag.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Grab);
            }
            let hovered = if dragging_id.is_some() { is_dragged } else { ui.rect_contains_pointer(base) };
            let t = ctx.animate_bool_with_time(id.with("h"), hovered, 0.2);
            if t > 0.0 && t < 1.0 {
                ctx.request_repaint();
            }
            let r = base.translate(Vec2::new(0.0, -2.0 * t));
            let st = stats.get(&host.id);
            let has_result = st.map(|s| s.sent > 0).unwrap_or(false);
            let lost = has_result && !st.map(|s| s.last_ok).unwrap_or(true);
            let is_lost = lost && host.enabled;
            let dim_card = !host.enabled || paused;

            let mut builder = UiBuilder::new().max_rect(r.expand(30.0));
            if is_dragged {
                // Lift the dragged card above the others, on an opaque backing.
                builder = builder.layer_id(egui::LayerId::new(egui::Order::Foreground, id.with("lifted")));
            }
            let mut cui = ui.new_child(builder);
            if is_dragged {
                cui.set_clip_rect(ctx.content_rect());
                cui.painter().rect_filled(r, 16.0, p.panel_solid.c32());
            }
            if dim_card {
                cui.multiply_opacity(0.62);
            }
            let hc = host_c(host);
            // Shadow, background and border
            if t > 0.0 {
                self.kit.shadow(cui.painter(), r, 16.0, 22.0, 44.0, -26.0, C::rgba(0, 0, 0, 0.55 * t));
            }
            self.kit.shadow_soft(cui.painter(), r, 16.0);
            let tint = if self.kit.flat { 0.0 } else { 0.10 };
            let layers = [
                Layer::Radial { rx: 300.0, ry: 150.0, x: 102.0, y: -8.0, color: hc.fade(tint), stop: 0.72 },
                Layer::Linear(165.0, WHITE.alpha(0.04), WHITE.alpha(0.012)),
            ];
            let border = if is_lost { p.red.fade(0.32) } else { p.stroke.lerp(hc.mix(0.30, p.stroke), t) };
            self.kit.bg(&cui, r, 16.0, &layers, Some(border));
            // Left accent bar
            let bar = Rect::from_min_max(Pos2::new(r.left() + 1.0, r.top() + 21.0), Pos2::new(r.left() + 3.0, r.bottom() - 21.0));
            let (bar_c, bar_a) = if is_lost { (p.red, 0.9) } else { (hc, 0.5 + 0.45 * t) };
            self.kit.shadow(cui.painter(), bar, 1.0, 0.0, 14.0, 0.0, bar_c.fade(if is_lost { 0.5 } else { 0.7 } * bar_a));
            cui.painter().rect_filled(bar, 1.0, bar_c.alpha(bar_a).c32());

            let x0 = r.left() + 17.0;
            let x1 = r.right() - 17.0;
            let y0 = r.top() + 16.0;
            // Dot
            let dot_c = if is_lost { p.red } else { hc };
            let pulse = if is_lost { 0.675 + 0.325 * ((time as f32 / 1.6 * std::f32::consts::TAU).cos()) } else { 1.0 };
            let dot = Pos2::new(x0 + 4.0, y0 + 35.1 / 2.0);
            {
                let mut dp = cui.painter().clone();
                dp.multiply_opacity(pulse);
                self.kit.shadow(&dp, Rect::from_center_size(dot, Vec2::splat(8.0)), 4.0, 0.0, 10.0, 0.0, dot_c.fade(if is_lost { 0.6 } else { 0.55 }));
                if !self.kit.flat {
                    dp.circle_filled(dot, 7.0, dot_c.fade(0.16).c32());
                }
                dp.circle_filled(dot, 4.0, dot_c.c32());
            }
            // Badge or actions
            let show_actions = hovered || !host.enabled;
            let badge_font = fl(Face::Text, W::B750, 9.0, 0.07);
            let badge_text = host.category.to_uppercase();
            let bw = self.kit.width(ui, &badge_text, &badge_font) + 12.0;
            let badge = Rect::from_min_size(Pos2::new(x1 - bw, y0 + 35.1 / 2.0 - 9.5), Vec2::new(bw, 19.0));
            let id_right = if show_actions { r.right() - 11.0 - 85.0 - 8.0 } else { badge.left() - 9.0 };
            // Title + address
            let h3 = fl(Face::Text, W::S650, 13.0, -0.008);
            self.kit.text_clip(&cui, Pos2::new(x0 + 17.0, y0 + lh(13.0) / 2.0), Align2::LEFT_CENTER, &host.label, &h3, p.text, id_right - x0 - 17.0);
            let addr = format!("{}{} · {}", host.address, if host.mode == "tcp" { format!(":{}", host.port) } else { String::new() }, host.mode.to_uppercase());
            let af = f(Face::Mono, W::R400, 10.5);
            self.kit.text_clip(&cui, Pos2::new(x0 + 17.0, y0 + lh(13.0) + 1.0 + lh(10.5) / 2.0), Align2::LEFT_CENTER, &addr, &af, p.dim, id_right - x0 - 17.0);
            if !show_actions {
                let (bc, bbg) = if host.category == "wan" { (p.amber, p.amber.fade(0.10)) } else { (p.accent_text, p.accent.fade(0.10)) };
                cui.painter().rect_filled(badge, 5.0, bbg.c32());
                self.kit.text(&cui, badge.center(), Align2::CENTER_CENTER, &badge_text, &badge_font, bc);
            }

            // Value row
            let y1 = y0 + 35.1 + 13.0;
            let (value, value_c, size, unit_visible, quality, q_cls) = if !host.enabled {
                ("Paused".to_string(), p.dim, 26.0, false, "Disabled", "idle")
            } else if !has_result {
                ("—".to_string(), p.dim, 26.0, true, "Waiting", "idle")
            } else if lost {
                ("Lost".to_string(), p.red, 28.0, false, "Offline", "lost")
            } else {
                let last = st.and_then(|s| s.last);
                let (label, cls) = fmt::quality(&host.category, last);
                let color = match cls {
                    "excellent" => p.green,
                    "fair" => p.amber,
                    "poor" => p.red,
                    _ => p.text,
                };
                (last.map(|v| fmt::fmt_ms(Some(v))).unwrap_or_else(|| "—".into()), color, 34.0, true, label, cls)
            };
            let ls = if size >= 34.0 { -0.045 } else { -0.02 };
            let vf = fl(Face::Display, W::S650, size, ls);
            let vr = self.kit.text(&cui, Pos2::new(x0, y1 + size / 2.0), Align2::LEFT_CENTER, &value, &vf, value_c);
            let baseline = vr.top() + self.kit.ascent(ui, &vf);
            if unit_visible {
                let uf = f(Face::Text, W::S600, 11.5);
                self.kit.text_baseline(&cui, vr.right() + 6.0, baseline, "ms", &uf, p.dim);
            }
            let qf = fl(Face::Text, W::B750, 9.5, 0.065);
            let qtext = quality.to_uppercase();
            let qw = self.kit.width(ui, &qtext, &qf) + 14.0 + 2.0;
            let qh = 3.0 * 2.0 + lh(9.5) + 2.0;
            let qr = Rect::from_min_size(Pos2::new(x1 - qw, y1 + 18.0 - qh / 2.0), Vec2::new(qw, qh));
            let (qc, qbg, qborder) = match q_cls {
                "excellent" => (p.green, p.green.fade(0.09), p.green.fade(0.18)),
                "good" => (p.accent_text, p.accent.fade(0.08), p.accent.fade(0.16)),
                "fair" => (p.amber, p.amber.fade(0.09), p.amber.fade(0.18)),
                "poor" | "lost" => (p.red, p.red.fade(0.10), p.red.fade(0.20)),
                _ => (p.dim, p.muted.fade(0.08), C::TRANSPARENT),
            };
            cui.painter().rect_filled(qr, qh / 2.0, qbg.c32());
            if qborder.a > 0.0 {
                cui.painter().rect_stroke(qr, qh / 2.0, Stroke::new(1.0, qborder.c32()), egui::StrokeKind::Inside);
            }
            self.kit.text(&cui, qr.center(), Align2::CENTER_CENTER, &qtext, &qf, qc);

            // Sparkline
            let y2 = y1 + 36.0 + 7.0;
            let spark = Rect::from_min_max(Pos2::new(x0, y2), Pos2::new(x1, y2 + 44.0));
            {
                let mut sui = cui.new_child(UiBuilder::new().max_rect(spark.expand(2.0)));
                sui.multiply_opacity(0.95);
                chart::draw_spark(&sui, spark, history.get(&host.id), &host.color, p.red.alpha(0.75), self.s.graph_window_sec, self.s.smooth_graphs, spark_now);
            }

            // Metrics
            let y3 = y2 + 44.0 + 5.0;
            self.kit.hline(&cui, x0, x1, y3);
            let ws = window_stats(history.get(&host.id), self.s.graph_window_sec);
            let cell_w = (x1 - x0 - 16.0) / 3.0;
            let mf = fl(Face::Text, W::B700, 9.0, 0.08);
            let vf2 = f(Face::Text, W::S600, 12.0);
            let metrics = [
                ("AVG", ws.avg.map(|v| format!("{} ms", fmt::fmt_ms(Some(v)))).unwrap_or_else(|| "-".into()), p.text),
                (
                    "JITTER",
                    ws.jitter.map(|v| format!("{} ms", fmt::fmt_ms(Some(v)))).unwrap_or_else(|| "-".into()),
                    if ws.jitter.map(|j| j > 25.0).unwrap_or(false) { p.amber } else { p.text },
                ),
                (
                    "LOSS",
                    if ws.sent > 0 { format!("{}%", fmt::to_fixed(ws.loss, 1)) } else { "-".into() },
                    if ws.sent > 0 && ws.loss >= 2.0 {
                        p.red
                    } else if ws.sent > 0 && ws.loss > 0.0 {
                        p.amber
                    } else {
                        p.text
                    },
                ),
            ];
            for (k, (label, value, color)) in metrics.into_iter().enumerate() {
                let mx = x0 + k as f32 * (cell_w + 8.0);
                let ly = y3 + 1.0 + 9.0;
                self.kit.text(&cui, Pos2::new(mx, ly + lh(9.0) / 2.0), Align2::LEFT_CENTER, label, &mf, p.dim);
                self.kit.text(&cui, Pos2::new(mx, ly + lh(9.0) + 2.0 + lh(12.0) / 2.0), Align2::LEFT_CENTER, &value, &vf2, color);
            }

            // Hover actions (drawn last, on top).
            if show_actions {
                let ar = Rect::from_min_size(Pos2::new(r.right() - 11.0 - 85.0, r.top() + 11.0), Vec2::new(85.0, 31.0));
                cui.painter().rect_filled(ar, 9.0, p.panel_solid.fade(0.84).c32());
                cui.painter().rect_stroke(ar, 9.0, Stroke::new(1.0, p.stroke.c32()), egui::StrokeKind::Inside);
                let b0 = Rect::from_min_size(Pos2::new(ar.left() + 3.0, ar.top() + 3.0), Vec2::splat(25.0));
                let b1 = b0.translate(Vec2::new(27.0, 0.0));
                let b2 = b1.translate(Vec2::new(27.0, 0.0));
                let is_on = !host.enabled;
                if is_on {
                    cui.painter().rect_filled(b0, 6.0, p.accent_soft.c32());
                }
                let (c0, h0) = if is_on { (p.accent_text, p.accent_text) } else { (p.muted, p.text) };
                let r0 = self.kit.icon_btn(&mut cui, b0, id.with("toggle"), if host.enabled { Icon::Pause } else { Icon::PlayCard }, 15.0, c0, h0, if is_on { C::TRANSPARENT } else { p.muted.fade(0.12) }, 6.0);
                if r0.on_hover_text(if host.enabled { "Disable target" } else { "Enable target" }).clicked() {
                    action = Some((0, host.clone()));
                }
                let r1 = self.kit.icon_btn(&mut cui, b1, id.with("edit"), Icon::Edit, 15.0, p.muted, p.text, p.muted.fade(0.12), 6.0);
                if r1.on_hover_text("Edit target").clicked() {
                    action = Some((1, host.clone()));
                }
                let r2 = self.kit.icon_btn(&mut cui, b2, id.with("remove"), Icon::Trash, 15.0, p.muted, p.red, p.red.fade(0.12), 6.0);
                if r2.on_hover_text("Remove target").clicked() {
                    action = Some((2, host.clone()));
                }
            }
        }
        // Act only after the history lock is released.
        drop(history);
        if let Some((host_id, to)) = dropped {
            self.card_drag = None;
            core.move_host(&host_id, to);
        }
        match action {
            Some((0, host)) => self.toggle_host(&host, &ctx),
            Some((1, host)) => self.open_host_modal(Some(&host.id), &ctx),
            Some((_, host)) => self.remove_host(&host, &ctx),
            None => {}
        }
        rows as f32 * card_h + (rows - 1) as f32 * 13.0
    }

    /* ------------------------------- targets ----------------------------- */

    pub(super) fn targets(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let detecting = self.detecting;
        let buttons = [
            (if detecting { None } else { Some(Icon::Refresh) }, if detecting { "Detecting…" } else { "Detect network" }),
            (Some(Icon::Plus), "Add target"),
        ];
        let rects = self.action_rects(ui, c, &buttons);
        let actions_w = rects[1].right() - rects[0].left();
        let mut y = c.top() + self.view_head(ui, c, "Targets", "Probe local devices and internet endpoints side by side.", actions_w, f32::INFINITY);
        if self.kit.btn(ui, rects[0], Id::new("tg-detect"), BtnKind::Ghost, buttons[0].0, buttons[0].1, false, !detecting).clicked() {
            self.detect_network();
        }
        if self.kit.btn(ui, rects[1], Id::new("tg-add"), BtnKind::Primary, buttons[1].0, buttons[1].1, false, true).clicked() {
            self.open_host_modal(None, &ctx);
        }

        y += self.gateway_panel(ui, c, y) + 16.0;

        // Table
        let hosts = self.s.hosts.clone();
        let stats = self.core.stats.lock().clone();
        let n = hosts.len();
        let body_h = if n == 0 { 44.0 * 2.0 + lh(12.0) + 11.0 + 30.0 } else { n as f32 * 54.0 };
        let panel = Rect::from_min_size(Pos2::new(c.left(), y), Vec2::new(c.width(), 1.0 + 4.0 + 36.0 + 1.0 + body_h + 4.0 + 1.0));
        self.kit.panel(ui, panel);
        let row_l = panel.left() + 1.0 + 6.0;
        let row_r = panel.right() - 1.0 - 6.0;
        let avail = row_r - row_l - 24.0;
        let narrow = ctx.content_rect().width() <= 1360.0;
        let fixed = if narrow { [86.0, 86.0, 112.0, 72.0] } else { [100.0, 92.0, 128.0, 76.0] };
        let (min_a, min_b, fa, fb) = if narrow { (140.0, 130.0, 1.4, 1.2) } else { (170.0, 150.0, 1.5, 1.3) };
        let free = avail - 60.0 - fixed.iter().sum::<f32>();
        let (mut wa, mut wb) = (free * fa / (fa + fb), free * fb / (fa + fb));
        if wa < min_a {
            wa = min_a;
            wb = (free - wa).max(min_b);
        } else if wb < min_b {
            wb = min_b;
            wa = (free - wb).max(min_a);
        }
        let widths = [wa, wb, fixed[0], fixed[1], fixed[2], fixed[3]];
        let mut xs = [0.0f32; 6];
        let mut x = row_l + 12.0;
        for (i, w) in widths.iter().enumerate() {
            xs[i] = x;
            x += w + 12.0;
        }
        let head_top = panel.top() + 1.0 + 4.0;
        let hf = fl(Face::Text, W::B750, 9.5, 0.09);
        for (i, label) in ["TARGET", "ADDRESS", "PROBE", "CATEGORY", "STATUS"].iter().enumerate() {
            self.kit.text(ui, Pos2::new(xs[i], head_top + 18.0), Align2::LEFT_CENTER, label, &hf, p.dim);
        }
        self.kit.hline(ui, row_l, row_r, head_top + 36.0);
        let mut ry = head_top + 37.0;
        if n == 0 {
            let tf = f(Face::Text, W::R400, 12.0);
            let cx = (row_l + row_r) / 2.0;
            self.kit.text(ui, Pos2::new(cx, ry + 44.0 + lh(12.0) / 2.0), Align2::CENTER_CENTER, "No targets yet.", &tf, p.muted);
            let bw = self.kit.btn_width(ui, None, "Add your first target", true);
            let br = Rect::from_min_size(Pos2::new(cx - bw / 2.0, ry + 44.0 + lh(12.0) + 11.0), Vec2::new(bw, 30.0));
            if self.kit.btn(ui, br, Id::new("tg-add3"), BtnKind::Primary, None, "Add your first target", true, true).clicked() {
                self.open_host_modal(None, &ctx);
            }
        }
        for (i, host) in hosts.iter().enumerate() {
            if i > 0 {
                self.kit.hline(ui, row_l, row_r, ry);
                ry += 1.0;
            }
            let row_h = if i > 0 { 53.0 } else { 54.0 };
            let rr = Rect::from_min_max(Pos2::new(row_l, ry), Pos2::new(row_r, ry + row_h));
            let id = Id::new(("trow", &host.id));
            if ui.rect_contains_pointer(rr) {
                ui.painter().rect_filled(rr, 0.0, p.muted.fade(0.045).c32());
            }
            let mut rui = ui.new_child(UiBuilder::new().max_rect(rr));
            if !host.enabled {
                rui.multiply_opacity(0.5);
            }
            let cy = rr.center().y;
            let hc = host_c(host);
            let dot = Pos2::new(xs[0] + 3.5, cy);
            self.kit.shadow(rui.painter(), Rect::from_center_size(dot, Vec2::splat(7.0)), 3.5, 0.0, 10.0, 0.0, hc.fade(0.55));
            if !self.kit.flat {
                rui.painter().circle_filled(dot, 6.5, hc.fade(0.16).c32());
            }
            rui.painter().circle_filled(dot, 3.5, hc.c32());
            let nf = f(Face::Text, W::S600, 12.5);
            let nr = self.kit.text_clip(&rui, Pos2::new(xs[0] + 16.0, cy), Align2::LEFT_CENTER, &host.label, &nf, p.text, widths[0] - 16.0);
            let catf = fl(Face::Text, W::B700, 9.0, 0.05);
            let base = nr.top() + self.kit.ascent(ui, &nf);
            if nr.right() < xs[0] + widths[0] + 30.0 {
                self.kit.text_baseline(&rui, nr.right(), base, if host.category == "wan" { "WAN" } else { "LAN" }, &catf, p.dim);
            }
            let addr = format!("{}{}", host.address, if host.mode == "tcp" { format!(":{}", host.port) } else { String::new() });
            let af = f(Face::Mono, W::R400, 11.0);
            let ar = self.kit.text_clip(&rui, Pos2::new(xs[1], cy), Align2::LEFT_CENTER, &addr, &af, p.muted, widths[1]);
            let _ = rui.interact(ar, id.with("addr"), Sense::hover()).on_hover_text(&addr);
            let chip_font = fl(Face::Text, W::S650, 10.0, 0.015);
            let probe = Rect::from_min_size(Pos2::new(xs[2], cy - 10.5), Vec2::new(widths[2], 21.0));
            rui.painter().rect_filled(probe, 6.0, p.muted.fade(0.10).c32());
            self.kit.text(&rui, Pos2::new(probe.left() + 7.0, cy), Align2::LEFT_CENTER, if host.mode == "tcp" { "TCP" } else { "ICMP" }, &chip_font, p.muted);
            let cat = Rect::from_min_size(Pos2::new(xs[3], cy - 10.5), Vec2::new(widths[3], 21.0));
            let (cc, cbg) = if host.category == "wan" { (p.amber, p.amber.fade(0.09)) } else { (p.accent_text, p.accent.fade(0.09)) };
            rui.painter().rect_filled(cat, 6.0, cbg.c32());
            self.kit.text(&rui, Pos2::new(cat.left() + 7.0, cy), Align2::LEFT_CENTER, if host.category == "wan" { "WAN" } else { "LOCAL" }, &chip_font, cc);
            // Status
            let st = stats.get(&host.id);
            let (text, state) = if !host.enabled {
                ("Paused".to_string(), 0)
            } else {
                match st {
                    None => ("Waiting".to_string(), 0),
                    Some(s) if s.sent == 0 => ("Waiting".to_string(), 0),
                    Some(s) if !s.last_ok => ("No reply".to_string(), 2),
                    Some(s) => (s.last.map(|v| format!("{} ms", fmt::fmt_ms(Some(v)))).unwrap_or_else(|| "—".into()), 1),
                }
            };
            let sd = Pos2::new(xs[4] + 3.0, cy);
            match state {
                1 => {
                    self.kit.shadow(rui.painter(), Rect::from_center_size(sd, Vec2::splat(6.0)), 3.0, 0.0, 7.0, 0.0, p.green.fade(0.6));
                    rui.painter().circle_filled(sd, 3.0, p.green.c32());
                }
                2 => {
                    self.kit.shadow(rui.painter(), Rect::from_center_size(sd, Vec2::splat(6.0)), 3.0, 0.0, 7.0, 0.0, p.red.fade(0.6));
                    rui.painter().circle_filled(sd, 3.0, p.red.c32());
                }
                _ => {
                    rui.painter().circle_filled(sd, 3.0, p.dim.c32());
                }
            }
            let sf = f(Face::Text, W::S600, 11.5);
            self.kit.text(&rui, Pos2::new(sd.x + 3.0 + 7.0, cy), Align2::LEFT_CENTER, &text, &sf, p.text);
            // Actions
            let right = xs[5] + widths[5];
            let trash = Rect::from_min_size(Pos2::new(right - 26.0, cy - 13.0), Vec2::splat(26.0));
            let edit = trash.translate(Vec2::new(-28.0, 0.0));
            let sw = Rect::from_min_size(Pos2::new(edit.left() - 2.0 - 32.0, cy - 9.0), Vec2::new(32.0, 18.0));
            let toggled = self.kit.switch(&mut rui, sw, id.with("sw"), host.enabled);
            let _ = rui.interact(sw, id.with("sw-tip"), Sense::hover()).on_hover_text(if host.enabled { "Pause this target" } else { "Enable this target" });
            if toggled {
                if let Err(err) = self.core.update_host(&host.id, json!({ "enabled": !host.enabled })) {
                    self.toast("Could not update target", err, crate::core::Tone::Danger, &ctx);
                }
            }
            if self.kit.icon_btn(&mut rui, edit, id.with("edit"), Icon::Edit, 15.0, p.muted, p.text, p.muted.fade(0.12), 8.0).on_hover_text("Edit target").clicked() {
                self.open_host_modal(Some(&host.id), &ctx);
            }
            if self.kit.icon_btn(&mut rui, trash, id.with("rm"), Icon::Trash, 15.0, p.muted, p.red, p.red.fade(0.12), 8.0).on_hover_text("Remove target").clicked() {
                self.remove_host(host, &ctx);
            }
            ry += row_h;
        }
        y += panel.height();
        y - c.top()
    }

    fn gateway_panel(&mut self, ui: &mut Ui, c: Rect, top: f32) -> f32 {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let g = self.core.gateway.lock().clone();
        let (title, info, add_visible) = match &g {
            None => ("Looking for your gateway…".to_string(), "Windows networking details will appear here.".to_string(), false),
            Some(g) => match &g.gateway {
                None => ("No default gateway detected".into(), "Add local devices and internet endpoints manually.".into(), false),
                Some(gw) => {
                    let title = format!("{}{}", gw, g.gateway_interface.as_ref().map(|i| format!(" · {i}")).unwrap_or_default());
                    let mut parts = vec![];
                    if let Some(ip) = &g.local_ip {
                        parts.push(format!("this computer is {ip}"));
                    }
                    if g.routes.len() > 1 {
                        parts.push(format!("{} default routes", g.routes.len()));
                    }
                    let info = if parts.is_empty() { "Gateway detected.".into() } else { parts.join(" · ") };
                    let exists = self.s.hosts.iter().any(|h| &h.address == gw);
                    (title, info, !exists)
                }
            },
        };
        let mut chips: Vec<String> = vec![];
        if let Some(g) = &g {
            let mut seen = std::collections::HashSet::new();
            for iface in g.interfaces.iter().filter(|i| !i.is_virtual) {
                if iface.address.is_empty() || !seen.insert(iface.address.clone()) {
                    continue;
                }
                chips.push(format!("{} · {}", iface.name, iface.address));
            }
            if let Some(ip) = &g.local_ip {
                if !seen.contains(ip) {
                    chips.push(format!("local · {ip}"));
                }
            }
        }
        let btn_w = if add_visible { self.kit.btn_width(ui, None, "Add gateway target", true) } else { 0.0 };
        let body_l = c.left() + 1.0 + 19.0 + 44.0 + 15.0;
        let body_r = c.right() - 1.0 - 19.0 - if add_visible { btn_w + 15.0 } else { 15.0 };
        // Chip rows
        let chip_font = f(Face::Mono, W::S650, 10.0);
        let mut chip_pos = vec![];
        let (mut x, mut row) = (body_l, 0usize);
        for chip in &chips {
            let w = self.kit.width(ui, chip, &chip_font) + 14.0;
            if x + w > body_r && x > body_l {
                x = body_l;
                row += 1;
            }
            chip_pos.push((x, row, w));
            x += w + 5.0;
        }
        let chip_rows = if chips.is_empty() { 0 } else { row + 1 };
        let body_h = 19.575 + 2.0 + 20.3 + 2.0 + 16.675 + if chip_rows > 0 { 8.0 + chip_rows as f32 * 25.0 - 5.0 } else { 0.0 };
        let inner_h = body_h.max(44.0).max(if add_visible { 30.0 } else { 0.0 });
        let panel = Rect::from_min_size(Pos2::new(c.left(), top), Vec2::new(c.width(), inner_h + 34.0 + 2.0));
        self.kit.panel(ui, panel);
        let cy = panel.center().y;
        let icon = Rect::from_min_size(Pos2::new(c.left() + 20.0, cy - 22.0), Vec2::splat(44.0));
        self.kit.bg(ui, icon, 13.0, &[Layer::Solid(p.accent_soft)], Some(p.accent.fade(0.17)));
        self.kit.icon(ui, Icon::Router, icon.center(), 22.0, 1.6, p.accent_text);
        let mut y = cy - body_h / 2.0;
        let ef = fl(Face::Text, W::B750, 9.5, 0.1);
        self.kit.text(ui, Pos2::new(body_l, y + 19.575 / 2.0), Align2::LEFT_CENTER, "DETECTED NETWORK", &ef, p.dim);
        y += 19.575 + 2.0;
        let h3 = fl(Face::Display, W::S650, 14.0, -0.01);
        self.kit.text_clip(ui, Pos2::new(body_l, y + 10.15), Align2::LEFT_CENTER, &title, &h3, p.text, body_r - body_l);
        y += 20.3 + 2.0;
        let pf = f(Face::Text, W::R400, 11.5);
        self.kit.text_clip(ui, Pos2::new(body_l, y + 16.675 / 2.0), Align2::LEFT_CENTER, &info, &pf, p.muted, body_r - body_l);
        y += 16.675 + 8.0;
        for (chip, (x, row, w)) in chips.iter().zip(chip_pos) {
            let r = Rect::from_min_size(Pos2::new(x, y + row as f32 * 25.0), Vec2::new(w, 20.0));
            ui.painter().rect_filled(r, 6.0, p.muted.fade(0.10).c32());
            self.kit.text(ui, Pos2::new(r.left() + 7.0, r.center().y), Align2::LEFT_CENTER, chip, &chip_font, p.muted);
        }
        if add_visible {
            let br = Rect::from_min_size(Pos2::new(c.right() - 1.0 - 19.0 - btn_w, cy - 15.0), Vec2::new(btn_w, 30.0));
            if self.kit.btn(ui, br, Id::new("add-gateway"), BtnKind::Ghost, None, "Add gateway target", true, true).clicked() {
                if let Some(g) = &g {
                    if let Some(gw) = &g.gateway {
                        let label = g.gateway_interface.as_ref().map(|i| format!("Gateway ({i})")).unwrap_or_else(|| "Gateway".into());
                        let input = json!({ "label": label, "address": gw, "category": "local", "mode": "icmp", "port": 443, "enabled": true });
                        match self.core.add_host(input) {
                            Ok(()) => self.toast("Gateway added", gw.clone(), crate::core::Tone::Info, &ctx),
                            Err(err) => self.toast("Could not add gateway", err, crate::core::Tone::Danger, &ctx),
                        }
                    }
                }
            }
        }
        panel.height()
    }

    /* ------------------------------- logging ----------------------------- */

    pub(super) fn logging(&mut self, ui: &mut Ui, c: Rect) -> f32 {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let buttons = [(Some(Icon::Download), "Export session"), (Some(Icon::Folder), "Open folder")];
        let rects = self.action_rects(ui, c, &buttons);
        let actions_w = rects[1].right() - rects[0].left();
        let mut y = c.top() + self.view_head(ui, c, "Logging", "Keep a durable record of every probe, ready for Excel or a script.", actions_w, f32::INFINITY);
        if self.kit.btn(ui, rects[0], Id::new("lg-export"), BtnKind::Ghost, buttons[0].0, buttons[0].1, false, true).clicked() {
            self.export_session();
        }
        if self.kit.btn(ui, rects[1], Id::new("lg-open"), BtnKind::Ghost, buttons[1].0, buttons[1].1, false, true).clicked() {
            self.open_log_dir(&ctx);
        }

        let info = self.core.log_info();
        let enabled = info.as_ref().map(|i| i.enabled).unwrap_or(self.s.logging.enabled);

        // Hero
        let text = "Each result is appended with a timestamp, the target, its latency, and the failure reason if a probe is lost.";
        let copy_w = (c.width() - 2.0 - 46.0 - 48.0 - 24.0).min(660.0);
        let pf = f(Face::Text, W::R400, 11.5);
        let ph = self.kit.para_height(ui, text, &pf, copy_w, 1.55);
        let copy_h = 19.575 + 3.0 + lh(17.0) + 4.0 + ph;
        let hero = Rect::from_min_size(Pos2::new(c.left(), y), Vec2::new(c.width(), copy_h + 42.0 + 2.0));
        self.kit.shadow_soft(ui.painter(), hero, 16.0);
        let layers = [
            Layer::Radial { rx: 420.0, ry: 200.0, x: 96.0, y: -20.0, color: p.accent.fade(0.11), stop: 0.7 },
            Layer::Linear(168.0, WHITE.alpha(0.04), WHITE.alpha(0.012)),
        ];
        self.kit.bg(ui, hero, 16.0, &layers, Some(p.stroke));
        let hx = hero.left() + 24.0;
        let mut hy = hero.top() + 22.0;
        let ef = fl(Face::Text, W::B750, 9.5, 0.1);
        self.kit.text(ui, Pos2::new(hx, hy + 19.575 / 2.0), Align2::LEFT_CENTER, "FILE LOGGING", &ef, p.dim);
        hy += 19.575 + 3.0;
        let h2 = fl(Face::Display, W::S650, 17.0, -0.015);
        self.kit.text(ui, Pos2::new(hx, hy + lh(17.0) / 2.0), Align2::LEFT_CENTER, "Persist every probe", &h2, p.text);
        hy += lh(17.0) + 4.0;
        self.kit.para(ui, Pos2::new(hx, hy), text, &pf, p.muted, copy_w, 1.55);
        let sw = Rect::from_min_size(Pos2::new(hero.right() - 24.0 - 48.0, hero.center().y - 13.0), Vec2::new(48.0, 26.0));
        if self.kit.switch(ui, sw, Id::new("log-enabled"), enabled) {
            self.push(json!({ "logging": { "enabled": !enabled } }));
        }
        let _ = ui.interact(sw, Id::new("log-enabled-tip"), Sense::hover()).on_hover_text("Toggle file logging");
        y = hero.bottom() + 14.0;

        // Two panels
        let one_col = ctx.content_rect().width() <= 1140.0;
        let cols = if one_col { 1 } else { auto_fit(c.width(), 390.0, 14.0, 2) };
        let col_w = (c.width() - 14.0 * (cols - 1) as f32) / cols as f32;
        let left = Rect::from_min_size(Pos2::new(c.left(), y), Vec2::new(col_w, 0.0));
        let h_left = self.output_panel(ui, left, enabled);
        let right_top = if cols == 1 { y + h_left + 14.0 } else { y };
        let right = Rect::from_min_size(Pos2::new(if cols == 1 { c.left() } else { c.left() + col_w + 14.0 }, right_top), Vec2::new(col_w, 0.0));
        let h_right = self.session_panel(ui, right);
        let grid_bottom = if cols == 1 { right_top + h_right } else { y + h_left.max(h_right) };
        y = grid_bottom + 13.0;
        let foot = "Files are flushed to disk in short batches (about once a second). A daily file keeps long sessions easy to navigate.";
        let ff = f(Face::Text, W::R400, 10.5);
        y += self.kit.para(ui, Pos2::new(c.left() + 2.0, y), foot, &ff, p.dim, c.width() - 2.0, 1.55);
        y - c.top()
    }

    fn output_panel(&mut self, ui: &mut Ui, r: Rect, _enabled: bool) -> f32 {
        let p = self.kit.pal.clone();
        let (x0, x1) = (r.left() + 21.0, r.right() - 21.0);
        let mut y = r.top() + 1.0 + 18.0;
        // We paint the panel after measuring, so draw contents into a list of closures is
        // overkill: measure first.
        let info = self.core.log_info();
        let dir = info.as_ref().map(|i| i.dir.clone()).filter(|d| !d.is_empty()).unwrap_or_else(|| "—".into());
        let format = info.as_ref().map(|i| i.format.clone()).unwrap_or_else(|| self.s.logging.format.clone());
        let mode = info.as_ref().map(|i| i.mode.clone()).unwrap_or_else(|| self.s.logging.mode.clone());
        let fmt_opts = [("csv", "CSV"), ("jsonl", "JSONL")];
        let mode_opts = [("all", "All probes"), ("failures", "Failures only")];
        let slots = self.kit.reserve(ui);
        let h2 = fl(Face::Display, W::S650, 13.0, 0.01);
        self.kit.text(ui, Pos2::new(x0, y + lh(13.0) / 2.0), Align2::LEFT_CENTER, "Output", &h2, p.text);
        y += lh(13.0) + 6.0;
        let w = self.kit.select_width(ui, &fmt_opts);
        let (cr, h) = self.srow(ui, x0, x1, y, "Format", "CSV opens cleanly in Excel; JSONL is ideal for scripts.", p.dim, Vec2::new(w, 32.0));
        if let Some(v) = self.kit.select(ui, cr, Id::new("log-format"), &fmt_opts, &format, true) {
            self.push(json!({ "logging": { "format": v } }));
        }
        y += h;
        let w = self.kit.select_width(ui, &mode_opts);
        let (cr, h) = self.srow(ui, x0, x1, y, "What to log", "Log everything, or only failed probes.", p.dim, Vec2::new(w, 32.0));
        if let Some(v) = self.kit.select(ui, cr, Id::new("log-mode"), &mode_opts, &mode, true) {
            self.push(json!({ "logging": { "mode": v } }));
        }
        y += h;
        self.kit.hline(ui, x0, x1, y);
        let mut fy = y + 1.0 + 11.0;
        let lf = f(Face::Text, W::S600, 12.0);
        self.kit.text(ui, Pos2::new(x0, fy + 19.575 / 2.0), Align2::LEFT_CENTER, "Folder", &lf, p.text);
        fy += 19.575 + 2.0;
        let mf = f(Face::Mono, W::R400, 10.5);
        let dr = self.kit.text_clip(ui, Pos2::new(x0, fy + lh(10.5) / 2.0), Align2::LEFT_CENTER, &dir, &mf, p.dim, x1 - x0);
        let _ = ui.interact(dr, Id::new("log-dir-tip"), Sense::hover()).on_hover_text(&dir);
        fy += lh(10.5) + 9.0;
        let w1 = self.kit.btn_width(ui, None, "Choose folder", true);
        let b1 = Rect::from_min_size(Pos2::new(x0, fy), Vec2::new(w1, 30.0));
        if self.kit.btn(ui, b1, Id::new("choose-dir"), BtnKind::Ghost, None, "Choose folder", true, true).clicked() {
            self.choose_log_dir();
        }
        let w2 = self.kit.btn_width(ui, None, "Open", true);
        let b2 = Rect::from_min_size(Pos2::new(b1.right() + 7.0, fy), Vec2::new(w2, 30.0));
        if self.kit.btn(ui, b2, Id::new("open-dir2"), BtnKind::Ghost, None, "Open", true, true).clicked() {
            let ctx = ui.ctx().clone();
            self.open_log_dir(&ctx);
        }
        let total = fy + 30.0 + 11.0 + 18.0 + 1.0 - r.top();
        self.kit.panel_into(ui, slots, Rect::from_min_size(r.min, Vec2::new(r.width(), total)), &[]);
        total
    }

    fn session_panel(&mut self, ui: &mut Ui, r: Rect) -> f32 {
        let p = self.kit.pal.clone();
        let (x0, x1) = (r.left() + 21.0, r.right() - 21.0);
        let info = self.core.log_info();
        let enabled = info.as_ref().map(|i| i.enabled).unwrap_or(false);
        let error = info.as_ref().and_then(|i| i.last_error.clone());
        let note = if let Some(e) = &error {
            format!("Last error: {e}")
        } else if enabled {
            "A new file is created each day in the folder above.".into()
        } else {
            "Enable logging to start writing probe results to disk.".into()
        };
        let nf = f(Face::Text, W::R400, 10.5);
        let note_h = self.kit.para_height(ui, &note, &nf, x1 - x0, 1.55);
        let line_h = 8.0 + lh(11.5) + 8.0;
        let total = 1.0 + 18.0 + lh(13.0) + 6.0 + line_h * 4.0 + 3.0 + 10.0 + note_h + 18.0 + 1.0;
        let panel = Rect::from_min_size(r.min, Vec2::new(r.width(), total));
        self.kit.panel(ui, panel);
        let mut y = r.top() + 19.0;
        let h2 = fl(Face::Display, W::S650, 13.0, 0.01);
        self.kit.text(ui, Pos2::new(x0, y + lh(13.0) / 2.0), Align2::LEFT_CENTER, "Session status", &h2, p.text);
        y += lh(13.0) + 6.0;
        let file = info.as_ref().map(|i| i.file.clone()).unwrap_or_default();
        let file_name = if enabled && !file.is_empty() { file.rsplit(['\\', '/']).next().unwrap_or("—").to_string() } else { "—".into() };
        let (status, sc) = if enabled {
            if error.is_some() {
                ("Error", p.red)
            } else {
                ("Writing", p.green)
            }
        } else {
            ("Off", p.dim)
        };
        let lines = [
            ("Rows written", fmt::group(info.as_ref().map(|i| i.rows).unwrap_or(0)), p.text, false),
            ("Data written", fmt::fmt_bytes(info.as_ref().map(|i| i.bytes).unwrap_or(0)), p.text, false),
            ("Status", status.to_string(), sc, false),
            ("Current file", file_name, p.text, true),
        ];
        self.stat_lines(ui, x0, x1, y, &lines);
        y += line_h * 4.0 + 3.0 + 10.0;
        self.kit.para(ui, Pos2::new(x0, y), &note, &nf, p.dim, x1 - x0, 1.55);
        let _ = file;
        total
    }

    /// `.stat-lines` rows (label left, bold value right, divider between).
    pub(super) fn stat_lines(&mut self, ui: &mut Ui, x0: f32, x1: f32, top: f32, lines: &[(&str, String, C, bool)]) {
        let p = self.kit.pal.clone();
        let line_h = 8.0 + lh(11.5) + 8.0;
        let mut y = top;
        let lf = f(Face::Text, W::R400, 11.5);
        let vf = f(Face::Text, W::S600, 11.5);
        let mono = f(Face::Mono, W::S600, 10.5);
        for (i, (label, value, color, is_mono)) in lines.iter().enumerate() {
            if i > 0 {
                self.kit.hline(ui, x0, x1, y);
                y += 1.0;
            }
            let lr = self.kit.text(ui, Pos2::new(x0, y + line_h / 2.0), Align2::LEFT_CENTER, label, &lf, p.muted);
            let base = lr.top() + self.kit.ascent(ui, &lf);
            let font = if *is_mono { &mono } else { &vf };
            let w = self.kit.width(ui, value, font).min(x1 - lr.right() - 16.0);
            let asc = self.kit.ascent(ui, font);
            self.kit.text_clip(ui, Pos2::new(x1 - w, base - asc), Align2::LEFT_TOP, value, font, *color, w + 1.0);
            y += line_h;
        }
    }
}

