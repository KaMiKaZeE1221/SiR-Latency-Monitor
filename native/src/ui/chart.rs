//! Port of renderer/chart.js: the live latency chart and the card sparklines.

use super::fmt;
use super::kit::{f, Kit, Layer};
use super::theme::{Face, C, W};
use crate::model::HistoryPoint;
use crate::settings_model::Host;
use eframe::egui::{self, epaint, Align2, Color32, Mesh, Pos2, Rect, Shape, Stroke, Ui, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};

fn nice_step(raw: f64) -> f64 {
    if !(raw > 0.0) {
        return 1.0;
    }
    let pow = 10f64.powf(raw.log10().floor());
    let unit = raw / pow;
    let mult = if unit <= 1.0 {
        1.0
    } else if unit <= 2.0 {
        2.0
    } else if unit <= 5.0 {
        5.0
    } else {
        10.0
    };
    mult * pow
}

fn strip_zero(s: String) -> String {
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

fn estimate_interval(points: &VecDeque<HistoryPoint>) -> f64 {
    if points.len() < 2 {
        return 1000.0;
    }
    let (mut sum, mut count) = (0.0, 0);
    let mut i = points.len() - 1;
    while i > 0 && count < 6 {
        let delta = (points[i].0 - points[i - 1].0) as f64;
        if delta > 0.0 && delta < 120000.0 {
            sum += delta;
        }
        i -= 1;
        count += 1;
    }
    if count > 0 { (sum / count as f64).max(100.0) } else { 1000.0 }
}

#[derive(Clone, Copy)]
struct Pt {
    t: i64,
    v: f64,
}

/// Splits a host's history into drawable segments (`draw()` in chart.js).
fn segments(points: &VecDeque<HistoryPoint>, t_min: i64, t_max: i64, smooth: bool) -> Vec<Vec<Pt>> {
    let mut segs = vec![];
    let mut current: Vec<Pt> = vec![];
    let mut carry: Option<f64> = None;
    for p in points {
        if p.0 < t_min {
            if let Some(v) = p.1 {
                carry = Some(v);
            }
            continue;
        }
        match p.1 {
            None => {
                if smooth {
                    let last = current.last().map(|c| c.v).or(carry);
                    match last {
                        Some(v) => current.push(Pt { t: p.0, v }),
                        None => {
                            if current.len() > 1 {
                                segs.push(std::mem::take(&mut current));
                            }
                            current.clear();
                        }
                    }
                } else {
                    if current.len() > 1 {
                        segs.push(std::mem::take(&mut current));
                    }
                    current.clear();
                }
            }
            Some(v) => {
                if smooth && current.is_empty() {
                    if let Some(c) = carry {
                        current.push(Pt { t: t_min, v: c });
                    }
                }
                current.push(Pt { t: p.0, v });
            }
        }
    }
    if smooth {
        if let Some(last) = current.last().copied() {
            if t_max - last.t > 1200 {
                current.push(Pt { t: t_max, v: last.v });
            }
        }
    }
    if current.len() > 1 {
        segs.push(current);
    }
    segs
}

fn c32(hex: &str, alpha: f32) -> Color32 {
    C::hex(hex).alpha(alpha).c32()
}

/// Vertical-gradient area under a polyline, fading to transparent at `base_y`.
fn area_mesh(points: &[Pos2], top_y: f32, base_y: f32, color: &str, alpha: f32, base_alpha: f32) -> Mesh {
    let mut mesh = Mesh::default();
    let span = (base_y - top_y).max(1.0);
    let color_at = |y: f32| {
        let t = ((y - top_y) / span).clamp(0.0, 1.0);
        c32(color, alpha + (base_alpha - alpha) * t)
    };
    for (i, p) in points.iter().enumerate() {
        mesh.colored_vertex(*p, color_at(p.y));
        mesh.colored_vertex(Pos2::new(p.x, base_y), color_at(base_y));
        if i > 0 {
            let k = (i as u32) * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    mesh
}

/// Line with the canvas `shadowBlur` glow approximated by two soft underlays.
fn glow_line(painter: &egui::Painter, points: Vec<Pos2>, width: f32, color: &str, flat: bool) {
    if points.len() < 2 {
        return;
    }
    if flat {
        painter.add(Shape::line(points, Stroke::new(width, c32(color, 1.0))));
        return;
    }
    painter.add(Shape::line(points.clone(), Stroke::new(width + 6.0, c32(color, 0.06))));
    painter.add(Shape::line(points.clone(), Stroke::new(width + 2.8, c32(color, 0.14))));
    painter.add(Shape::line(points, Stroke::new(width, c32(color, 1.0))));
}

pub struct ChartInput<'a> {
    pub hosts: &'a [Host],
    pub history: &'a HashMap<String, VecDeque<HistoryPoint>>,
    pub window_sec: i64,
    pub visible: &'a HashSet<String>,
    pub smooth: bool,
    pub now: i64,
}

/// `LatencyChart.draw()` into `rect`, including the hover crosshair and tooltip.
pub fn draw_chart(kit: &mut Kit, ui: &mut Ui, rect: Rect, input: &ChartInput) {
    let pal = kit.pal.clone();
    let painter = ui.painter_at(rect.expand(2.0));
    let (w, h) = (rect.width(), rect.height());
    if w < 20.0 || h < 20.0 {
        return;
    }
    let light = pal.light;
    let grid = if light { C::rgba(15, 23, 42, 0.085) } else { C::rgba(255, 255, 255, 0.07) };
    let axis = f(Face::Text, W::M500, 10.0);
    let (pad_l, pad_r, pad_t, pad_b) = (42.0, 10.0, 10.0, 21.0);
    let plot_w = (w - pad_l - pad_r).max(1.0);
    let plot_h = (h - pad_t - pad_b).max(1.0);
    let base_y = rect.top() + pad_t + plot_h;
    let ox = rect.left();
    let oy = rect.top();

    let t_max = input.now;
    let t_min = t_max - input.window_sec * 1000;
    let visible_hosts: Vec<&Host> = input.hosts.iter().filter(|h| input.visible.contains(&h.id)).collect();
    let empty = VecDeque::new();
    let hist = |id: &str| input.history.get(id).unwrap_or(&empty);

    let mut max_value: f64 = 0.0;
    for host in &visible_hosts {
        for p in hist(&host.id).iter().rev() {
            if p.0 < t_min {
                break;
            }
            if let Some(v) = p.1 {
                max_value = max_value.max(v);
            }
        }
    }
    let target = if max_value > 0.0 { (max_value * 1.18).max(0.25) } else { 1.0 };
    let step = nice_step(target / 4.0);
    let y_max = step.max((target / step).ceil() * step);
    let tick_count = ((y_max / step).round() as i64).max(2);

    let x_for = |t: i64| ox + pad_l + ((t - t_min) as f32 / ((t_max - t_min).max(1)) as f32) * plot_w;
    let y_for = |v: f64| oy + pad_t + (1.0 - (v / y_max) as f32) * plot_h;
    let ppp = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp + 0.5 / ppp;

    for i in 0..=tick_count {
        let value = (i as f64 / tick_count as f64) * y_max;
        let y = base_y - (i as f32 / tick_count as f32) * plot_h;
        let color = if i == 0 {
            if light { C::rgba(15, 23, 42, 0.16) } else { C::rgba(255, 255, 255, 0.13) }
        } else {
            grid
        };
        painter.hline((ox + pad_l)..=(ox + w - pad_r), snap(y), Stroke::new(1.0, color.c32()));
        let label = if y_max < 1.0 {
            fmt::js_string((value * 100.0).round() / 100.0)
        } else if step < 1.0 || y_max < 10.0 {
            strip_zero(fmt::to_fixed(value, 1))
        } else {
            fmt::js_string(value.round())
        };
        kit.text(ui, Pos2::new(ox + pad_l - 8.0, y), Align2::RIGHT_CENTER, &label, &axis, pal.dim);
    }

    let label_count = 3;
    let with_seconds = input.window_sec <= 1800;
    for i in 1..=label_count {
        let ratio = i as f32 / (label_count + 1) as f32;
        let x = ox + pad_l + ratio * plot_w;
        painter.vline(snap(x), (oy + pad_t)..=base_y, Stroke::new(1.0, grid.c32()));
        let t = t_min + (ratio as f64 * (t_max - t_min) as f64) as i64;
        kit.text(ui, Pos2::new(x, base_y + 7.0), Align2::CENTER_TOP, &fmt::clock(t, with_seconds), &axis, pal.dim);
    }
    kit.text(ui, Pos2::new(ox + w - pad_r - 44.0, base_y + 7.0), Align2::LEFT_TOP, &fmt::clock(t_max, with_seconds), &axis, pal.dim);

    let msg = f(Face::Text, W::M500, 11.5);
    if visible_hosts.is_empty() {
        kit.text(ui, Pos2::new(ox + w / 2.0, oy + h / 2.0 - 6.0), Align2::CENTER_CENTER, "No targets selected", &msg, pal.muted);
        return;
    }
    let any_data = visible_hosts.iter().any(|h| hist(&h.id).iter().any(|p| p.0 >= t_min && p.1.is_some()));
    if !any_data {
        kit.text(ui, Pos2::new(ox + w / 2.0, oy + h / 2.0 - 8.0), Align2::CENTER_CENTER, "Waiting for the first samples…", &msg, pal.muted);
        return;
    }

    let single = visible_hosts.len() == 1;
    let red_tick = pal.red.alpha(0.65).c32();
    for host in &visible_hosts {
        for p in hist(&host.id) {
            if p.0 < t_min || p.2 != 0 {
                continue;
            }
            let x = x_for(p.0);
            painter.rect_filled(Rect::from_min_size(Pos2::new(x - 1.0, base_y - 4.0), Vec2::new(2.0, 4.0)), 0.0, red_tick);
        }
    }

    for host in &visible_hosts {
        let segs = segments(hist(&host.id), t_min, t_max, input.smooth);
        let fill_alpha = if single { 0.17 } else { 0.065 };
        for seg in &segs {
            let pts: Vec<Pos2> = seg.iter().map(|p| Pos2::new(x_for(p.t), y_for(p.v))).collect();
            painter.add(Shape::mesh(area_mesh(&pts, oy + pad_t, base_y, &host.color, fill_alpha, 0.0)));
        }
        let width = if single { 2.0 } else { 1.65 };
        for seg in &segs {
            let pts: Vec<Pos2> = seg.iter().map(|p| Pos2::new(x_for(p.t), y_for(p.v))).collect();
            glow_line(&painter, pts, width, &host.color, kit.flat);
        }
        if let Some(last) = segs.last().and_then(|s| s.last()) {
            let (x, y) = (x_for(last.t), y_for(last.v));
            if x >= ox + pad_l && x <= ox + w - pad_r {
                painter.circle_filled(Pos2::new(x, y), if single { 3.2 } else { 2.4 }, c32(&host.color, 1.0));
                painter.circle_stroke(Pos2::new(x, y), if single { 6.0 } else { 5.0 }, Stroke::new(2.0, c32(&host.color, 0.28)));
            }
        }
    }

    // Hover crosshair + tooltip
    let hover = ui.input(|i| i.pointer.hover_pos()).filter(|p| {
        let x = p.x - ox;
        rect.contains(*p) && x >= pad_l - 6.0 && x <= w - pad_r + 6.0
    });
    let Some(pointer) = hover else { return };
    if !ui.rect_contains_pointer(rect) {
        return;
    }
    let x = pointer.x.clamp(ox + pad_l, ox + w - pad_r);
    let time = t_min as f64 + ((x - ox - pad_l) / plot_w.max(1.0)) as f64 * (t_max - t_min) as f64;
    let dash = if light { C::rgba(15, 23, 42, 0.28) } else { C::rgba(255, 255, 255, 0.26) };
    painter.extend(Shape::dashed_line(&[Pos2::new(snap(x), oy + pad_t), Pos2::new(snap(x), base_y)], Stroke::new(1.0, dash.c32()), 3.0, 4.0));

    struct Row<'a> {
        host: &'a Host,
        lost: bool,
        latency: Option<f64>,
    }
    let mut rows = vec![];
    for host in &visible_hosts {
        let points = hist(&host.id);
        let mut nearest: Option<HistoryPoint> = None;
        let mut best = f64::INFINITY;
        for p in points.iter().rev() {
            let delta = (p.0 as f64 - time).abs();
            if delta < best {
                best = delta;
                nearest = Some(*p);
            }
            if (p.0 as f64) < time - 12000.0 {
                break;
            }
        }
        let Some(n) = nearest else { continue };
        let tolerance = (estimate_interval(points) * 2.6).max(2200.0);
        if best > tolerance {
            continue;
        }
        let is_loss = n.2 == 0;
        if !is_loss {
            if let Some(v) = n.1 {
                painter.circle_filled(Pos2::new(x_for(n.0), y_for(v)), 3.0, c32(&host.color, 1.0));
            }
        }
        rows.push(Row { host, lost: is_loss || n.1.is_none(), latency: n.1 });
    }
    if rows.is_empty() {
        return;
    }

    // .chart-tip
    let time_font = egui_font(W::S600, 10.0, 0.04);
    let row_font = f(Face::Text, W::R400, 11.0);
    let val_font = f(Face::Text, W::S650, 11.0);
    let time_text = fmt::clock(time as i64, true);
    let mut content_w = kit.width(ui, &time_text, &time_font);
    for r in &rows {
        let value = if r.lost { "lost".to_string() } else { format!("{} ms", fmt::chart_value(r.latency)) };
        let lw = kit.width(ui, &r.host.label, &row_font).min(150.0);
        content_w = content_w.max(6.0 + 8.0 + lw + 12.0 + kit.width(ui, &value, &val_font));
    }
    let tip_w = (content_w + 22.0 + 2.0).clamp(156.0, 240.0);
    let row_h = 20.0;
    let tip_h = 9.0 + 15.0 + 5.0 + rows.len() as f32 * row_h + 9.0;
    let mut left = x + 14.0;
    if left + tip_w > ox + w - 6.0 + 4.0 {
        left = x - tip_w - 14.0;
    }
    left = left.max(ox + 4.0 - 4.0);
    let mut top = oy + 14.0;
    if top + tip_h > oy + h - 6.0 {
        top = (oy + h - tip_h - 6.0).max(oy + 4.0);
    }
    let tip = Rect::from_min_size(Pos2::new(left, top), Vec2::new(tip_w, tip_h));
    let layer = egui::LayerId::new(egui::Order::Tooltip, ui.id().with("chart-tip"));
    let tp = ui.ctx().layer_painter(layer);
    kit.shadow_big(&tp, tip, 10.0);
    kit.bg_on(ui.ctx(), &tp, tip, 10.0, &[Layer::Solid(pal.panel_solid.alpha(0.92))], Some(pal.stroke_strong));
    let g = kit.galley(ui, &time_text, &time_font, pal.dim, None);
    tp.galley(Pos2::new(tip.left() + 11.0, tip.top() + 9.0), g, pal.dim.c32());
    let mut y = tip.top() + 9.0 + 15.0 + 5.0;
    for r in &rows {
        let cy = y + row_h / 2.0;
        tp.rect_filled(Rect::from_center_size(Pos2::new(tip.left() + 11.0 + 3.0, cy), Vec2::splat(6.0)), 2.0, c32(&r.host.color, 1.0));
        let value = if r.lost { "lost".to_string() } else { format!("{} ms", fmt::chart_value(r.latency)) };
        let vcol = if r.lost { pal.red } else { pal.text };
        let vg = kit.galley(ui, &value, &val_font, vcol, None);
        let vx = tip.right() - 11.0 - vg.size().x;
        tp.galley(Pos2::new(vx, cy - vg.size().y / 2.0), vg, vcol.c32());
        let mut job = egui::text::LayoutJob::single_section(
            r.host.label.clone(),
            egui::TextFormat { font_id: super::theme::font(Face::Text, W::R400, 11.0), color: pal.muted.c32(), ..Default::default() },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((vx - 8.0 - (tip.left() + 11.0 + 6.0 + 8.0)).max(10.0));
        let lg = ui.painter().layout_job(job);
        tp.galley(Pos2::new(tip.left() + 11.0 + 6.0 + 8.0, cy - lg.size().y / 2.0), lg, pal.muted.c32());
        y += row_h;
    }
}

fn egui_font(w: W, size: f32, ls: f32) -> super::kit::Font {
    super::kit::fl(Face::Text, w, size, ls)
}

/// `drawSparkline(canvas, points, color, windowSec, smooth)`.
pub fn draw_spark(ui: &Ui, rect: Rect, points: Option<&VecDeque<HistoryPoint>>, color: &str, red: C, window_sec: i64, smooth: bool, now: i64) {
    let painter = ui.painter_at(rect.expand(1.0));
    let (w, h) = (rect.width(), rect.height());
    let span = window_sec.max(1) * 1000;
    let t_min = now - span;
    let empty = VecDeque::new();
    let points = points.unwrap_or(&empty);
    let base_color = if crate::settings_model::normalize_color(Some(&serde_json::Value::String(color.to_string())), "").is_empty() { "#94a3b8" } else { color };

    let mut samples: Vec<(i64, f64)> = vec![];
    let mut carry: Option<f64> = None;
    for p in points {
        if p.0 < t_min {
            if let Some(v) = p.1 {
                carry = Some(v);
            }
            continue;
        }
        match p.1 {
            None => {
                if smooth {
                    if let Some(v) = samples.last().map(|s| s.1).or(carry) {
                        samples.push((p.0, v));
                    }
                }
            }
            Some(v) => {
                if smooth && samples.is_empty() {
                    if let Some(c) = carry {
                        samples.push((t_min, c));
                    }
                }
                samples.push((p.0, v));
            }
        }
    }
    if smooth {
        if let Some(last) = samples.last().copied() {
            if now - last.0 > 1200 {
                samples.push((now, last.1));
            }
        }
    }
    let ox = rect.left();
    let oy = rect.top();
    if samples.len() < 2 {
        if smooth {
            if let Some(v) = carry {
                let max_v = (v * 1.18).max(0.6);
                let y = oy + h - 3.0 - (v / max_v) as f32 * (h - 7.0);
                painter.hline((ox + 1.0)..=(ox + w - 1.0), y, Stroke::new(1.2, c32(base_color, 0.45)));
                return;
            }
        }
        painter.hline((ox + 1.0)..=(ox + w - 1.0), oy + h - 4.5, Stroke::new(1.0, c32(base_color, 0.22)));
        return;
    }
    let max_value = samples.iter().map(|s| s.1).fold(0.0, f64::max);
    let max_value = (max_value * 1.18).max(0.6);
    let x_for = |t: i64| ox + 1.0 + ((t - t_min) as f32 / ((now - t_min).max(1)) as f32) * (w - 2.0);
    let y_for = |v: f64| oy + h - 3.0 - (v / max_value) as f32 * (h - 7.0);
    let pts: Vec<Pos2> = samples.iter().map(|s| Pos2::new(x_for(s.0), y_for(s.1))).collect();
    // Gradient 0 → h: 0.26 → 0.01 alpha, closed at h - 2.
    let mut mesh = area_mesh(&pts, oy, oy + h - 2.0, base_color, 0.26, 0.01);
    // area_mesh interpolates from top_y; adjust so alpha follows the canvas gradient (0..h).
    for v in mesh.vertices.iter_mut() {
        let t = ((v.pos.y - oy) / h).clamp(0.0, 1.0);
        v.color = c32(base_color, 0.26 + (0.01 - 0.26) * t);
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(pts, Stroke::new(1.35, c32(base_color, 0.9))));
    let red_c = red.c32();
    for p in points {
        if p.0 < t_min || p.2 != 0 {
            continue;
        }
        let x = x_for(p.0);
        painter.rect_filled(Rect::from_min_size(Pos2::new(x - 0.75, oy + h - 2.5), Vec2::new(1.5, 2.5)), 0.0, red_c);
    }
    let _ = epaint::Shadow::NONE;
}
