//! Painting kit: CSS-like backgrounds (gradients rendered into small cached
//! textures so they clip to rounded corners), text, buttons, switches,
//! segmented controls, selects and inputs from styles.css.

use super::icons::{Icon, Icons};
use super::theme::{font, Face, Pal, C, W, WHITE};
use eframe::egui::{
    self, epaint, Align2, Color32, CornerRadius, FontId, Galley, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use std::collections::HashMap;
use std::sync::Arc;

/* ------------------------------ backgrounds ------------------------------ */

#[derive(Clone, Debug, PartialEq)]
pub enum Layer {
    /// `linear-gradient(<deg>, from, to)`
    Linear(f32, C, C),
    /// `radial-gradient(<rx>px <ry>px at <x>% <y>%, color, transparent <stop>%)`
    Radial { rx: f32, ry: f32, x: f32, y: f32, color: C, stop: f32 },
    /// `linear-gradient(<deg>, c0 p0, c1 p1, ...)` with positions in 0..1.
    Grad(f32, Vec<(f32, C)>),
    Solid(C),
}

impl Layer {
    fn eval(&self, x: f32, y: f32, w: f32, h: f32) -> C {
        match *self {
            Layer::Solid(c) => c,
            Layer::Linear(deg, a, b) => premul_lerp(a, b, linear_t(deg, x, y, w, h)),
            Layer::Grad(deg, ref stops) => {
                let t = linear_t(deg, x, y, w, h);
                let Some(first) = stops.first() else { return C::TRANSPARENT };
                if t <= first.0 {
                    return first.1;
                }
                for pair in stops.windows(2) {
                    let ((p0, c0), (p1, c1)) = (pair[0], pair[1]);
                    if t <= p1 {
                        return premul_lerp(c0, c1, ((t - p0) / (p1 - p0).max(0.0001)).clamp(0.0, 1.0));
                    }
                }
                stops.last().map(|s| s.1).unwrap_or(C::TRANSPARENT)
            }
            Layer::Radial { rx, ry, x: cx, y: cy, color, stop } => {
                let (cx, cy) = (cx / 100.0 * w, cy / 100.0 * h);
                let d = (((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)).sqrt();
                if d >= stop {
                    C::TRANSPARENT
                } else {
                    premul_lerp(color, C::TRANSPARENT, d / stop)
                }
            }
        }
    }
}

/// Position along a CSS linear gradient line (0 at the start, 1 at the end).
fn linear_t(deg: f32, x: f32, y: f32, w: f32, h: f32) -> f32 {
    let rad = deg.to_radians();
    let (dx, dy) = (rad.sin(), -rad.cos());
    let len = (w * dx).abs() + (h * dy).abs();
    (((x - w / 2.0) * dx + (y - h / 2.0) * dy) / len.max(0.001) + 0.5).clamp(0.0, 1.0)
}

/// CSS gradients interpolate in premultiplied space.
fn premul_lerp(a: C, b: C, t: f32) -> C {
    let alpha = a.a + (b.a - a.a) * t;
    if alpha <= 0.0 {
        return C::TRANSPARENT;
    }
    let ch = |ca: f32, cb: f32| (ca * a.a + (cb * b.a - ca * a.a) * t) / alpha;
    C { r: ch(a.r, b.r), g: ch(a.g, b.g), b: ch(a.b, b.b), a: alpha }
}

fn composite(layers: &[Layer], x: f32, y: f32, w: f32, h: f32) -> C {
    // The first CSS layer is painted on top.
    let mut out = C::TRANSPARENT;
    for layer in layers.iter().rev() {
        let top = layer.eval(x, y, w, h);
        let a = top.a + out.a * (1.0 - top.a);
        if a <= 0.0 {
            out = C::TRANSPARENT;
            continue;
        }
        out = C {
            r: (top.r * top.a + out.r * out.a * (1.0 - top.a)) / a,
            g: (top.g * top.a + out.g * out.a * (1.0 - top.a)) / a,
            b: (top.b * top.a + out.b * out.a * (1.0 - top.a)) / a,
            a,
        };
    }
    out
}

struct Cached {
    texture: TextureHandle,
    used: u64,
}

/* ---------------------------------- kit ---------------------------------- */

pub struct Kit {
    pub pal: Pal,
    pub icons: Icons,
    grads: HashMap<String, Cached>,
    pub frame: u64,
    pub open_select: Option<Id>,
    /// Flat look: no glows or shadows.
    pub flat: bool,
}

pub struct Slots(pub [egui::layers::ShapeIdx; 3]);

pub enum BtnKind {
    Ghost,
    Primary,
    Danger,
    DangerGhost,
    Plain,
}

pub struct Font {
    pub face: Face,
    pub w: W,
    pub size: f32,
    /// letter-spacing in em
    pub ls: f32,
}

pub const fn f(face: Face, w: W, size: f32) -> Font {
    Font { face, w, size, ls: 0.0 }
}
pub const fn fl(face: Face, w: W, size: f32, ls: f32) -> Font {
    Font { face, w, size, ls }
}

impl Kit {
    pub fn new(pal: Pal) -> Kit {
        Kit { pal, icons: Icons::default(), grads: HashMap::new(), frame: 0, open_select: None, flat: false }
    }

    pub fn begin_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        if frame % 120 == 0 {
            self.grads.retain(|_, c| frame - c.used < 240);
        }
    }

    /* ------------------------------- text ------------------------------- */

    pub fn galley(&self, ui: &Ui, text: &str, fnt: &Font, color: C, wrap: Option<f32>) -> Arc<Galley> {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: font(fnt.face, fnt.w, fnt.size),
                color: color.c32(),
                extra_letter_spacing: fnt.ls * fnt.size,
                ..Default::default()
            },
        );
        if let Some(w) = wrap {
            job.wrap.max_width = w;
        } else {
            job.wrap.max_width = f32::INFINITY;
        }
        ui.painter().layout_job(job)
    }

    /// Paints single-line text anchored at `pos`; returns its rect.
    pub fn text(&self, ui: &Ui, pos: Pos2, anchor: Align2, text: &str, fnt: &Font, color: C) -> Rect {
        let g = self.galley(ui, text, fnt, color, None);
        let rect = anchor.anchor_size(pos, g.size());
        ui.painter().galley(rect.min, g, color.c32());
        rect
    }

    /// Text truncated with an ellipsis to `max_w`.
    pub fn text_clip(&self, ui: &Ui, pos: Pos2, anchor: Align2, text: &str, fnt: &Font, color: C, max_w: f32) -> Rect {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_string(),
            egui::TextFormat { font_id: font(fnt.face, fnt.w, fnt.size), color: color.c32(), extra_letter_spacing: fnt.ls * fnt.size, ..Default::default() },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(1.0));
        let g = ui.painter().layout_job(job);
        let rect = anchor.anchor_size(pos, g.size());
        ui.painter().galley(rect.min, g, color.c32());
        rect
    }

    /// Distance from the top of a galley to its baseline.
    pub fn ascent(&self, ui: &Ui, fnt: &Font) -> f32 {
        let g = self.galley(ui, "0", fnt, WHITE, None);
        g.rows.first().map(|r| r.pos.y + r.row.glyphs.first().map(|gl| gl.pos.y).unwrap_or(0.0)).unwrap_or(fnt.size * 0.9)
    }

    /// Text whose baseline sits at `baseline_y` (flex `align-items: baseline`).
    pub fn text_baseline(&self, ui: &Ui, x: f32, baseline_y: f32, text: &str, fnt: &Font, color: C) -> Rect {
        let asc = self.ascent(ui, fnt);
        self.text(ui, Pos2::new(x, baseline_y - asc), Align2::LEFT_TOP, text, fnt, color)
    }

    pub fn width(&self, ui: &Ui, text: &str, fnt: &Font) -> f32 {
        self.galley(ui, text, fnt, WHITE, None).size().x
    }

    /// Wrapped paragraph; returns its height.
    pub fn para(&self, ui: &Ui, pos: Pos2, text: &str, fnt: &Font, color: C, wrap: f32, line_height: f32) -> f32 {
        let g = self.para_galley(ui, text, fnt, color, wrap, line_height);
        let h = g.size().y;
        ui.painter().galley(pos, g, color.c32());
        h
    }

    pub fn para_galley(&self, ui: &Ui, text: &str, fnt: &Font, color: C, wrap: f32, line_height: f32) -> Arc<Galley> {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: font(fnt.face, fnt.w, fnt.size),
                color: color.c32(),
                extra_letter_spacing: fnt.ls * fnt.size,
                line_height: Some((fnt.size * line_height).round()),
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
        job.wrap.max_width = wrap.max(10.0);
        ui.painter().layout_job(job)
    }

    pub fn para_height(&self, ui: &Ui, text: &str, fnt: &Font, wrap: f32, line_height: f32) -> f32 {
        self.para_galley(ui, text, fnt, WHITE, wrap, line_height).size().y
    }

    /* --------------------------- backgrounds ---------------------------- */

    /// A rounded box filled with CSS background layers, plus an optional border.
    pub fn bg(&mut self, ui: &Ui, rect: Rect, radius: f32, layers: &[Layer], border: Option<C>) {
        self.bg_on(ui.ctx(), ui.painter(), rect, radius, layers, border);
    }

    pub fn bg_on(&mut self, ctx: &egui::Context, painter: &egui::Painter, rect: Rect, radius: f32, layers: &[Layer], border: Option<C>) {
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return;
        }
        let only_solid = layers.iter().all(|l| matches!(l, Layer::Solid(_)));
        if only_solid {
            for l in layers.iter().rev() {
                if let Layer::Solid(c) = l {
                    painter.rect_filled(rect, radius, c.c32());
                }
            }
        } else if !layers.is_empty() {
            if let Some(shape) = self.fill_shape(ctx, rect, radius, layers) {
                painter.add(shape);
            }
        }
        if let Some(b) = border {
            painter.rect_stroke(rect, radius, Stroke::new(1.0, b.c32()), StrokeKind::Inside);
        }
    }

    /// Reserves paint slots so a panel background can be filled in after its
    /// contents were laid out (and its height is known).
    pub fn reserve(&self, ui: &Ui) -> Slots {
        let p = ui.painter();
        Slots([p.add(egui::Shape::Noop), p.add(egui::Shape::Noop), p.add(egui::Shape::Noop)])
    }

    /// `.panel` painted into reserved slots.
    pub fn panel_into(&mut self, ui: &Ui, slots: Slots, rect: Rect, layers: &[Layer]) {
        let color = if self.pal.light { C::rgba(15, 23, 42, 0.35) } else { C::rgba(0, 0, 0, 0.6) };
        let (oy, blur, spread) = if self.pal.light { (12.0, 26.0, -20.0) } else { (10.0, 30.0, -18.0) };
        let p = ui.painter();
        if self.flat {
        } else if let Some(mesh) = outer_shadow_mesh(rect, 16.0, oy, blur, spread, color) {
            p.set(slots.0[0], egui::Shape::mesh(mesh));
        }
        let default = [Layer::Linear(168.0, WHITE.alpha(0.032), WHITE.alpha(0.01))];
        let layers = if layers.is_empty() { &default[..] } else { layers };
        if let Some(fill) = self.fill_shape(ui.ctx(), rect, 16.0, layers) {
            p.set(slots.0[1], fill);
        }
        p.set(slots.0[2], egui::Shape::Rect(epaint::RectShape::stroke(rect, 16.0, Stroke::new(1.0, self.pal.stroke.c32()), StrokeKind::Inside)));
    }

    fn fill_shape(&mut self, ctx: &egui::Context, rect: Rect, radius: f32, layers: &[Layer]) -> Option<egui::Shape> {
        if rect.width() < 1.0 || rect.height() < 1.0 {
            return None;
        }
        // Radial layers are the coloured glows; the flat look leaves them out.
        let kept: Vec<Layer>;
        let layers = if self.flat && layers.iter().any(|l| matches!(l, Layer::Radial { .. })) {
            kept = layers.iter().filter(|l| !matches!(l, Layer::Radial { .. })).cloned().collect();
            if kept.is_empty() {
                return None;
            }
            &kept[..]
        } else {
            layers
        };
        let (w, h) = ((rect.width() / 4.0).round() * 4.0, (rect.height() / 4.0).round() * 4.0);
        let key = format!("{w}x{h}:{layers:?}");
        let frame = self.frame;
        let entry = self.grads.entry(key.clone()).or_insert_with(|| {
            let (tw, th) = (((w / 4.0).ceil() as usize).clamp(2, 512), ((h / 4.0).ceil() as usize).clamp(2, 512));
            let mut pixels = Vec::with_capacity(tw * th);
            for j in 0..th {
                for i in 0..tw {
                    let x = (i as f32 + 0.5) / tw as f32 * w;
                    let y = (j as f32 + 0.5) / th as f32 * h;
                    pixels.push(composite(layers, x, y, w, h).c32());
                }
            }
            let image = egui::ColorImage::new([tw, th], pixels);
            Cached { texture: ctx.load_texture(format!("grad-{key}"), image, TextureOptions::LINEAR), used: frame }
        });
        entry.used = frame;
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        Some(egui::Shape::Rect(epaint::RectShape::filled(rect, radius, Color32::WHITE).with_texture(entry.texture.id(), uv)))
    }

    /// CSS `box-shadow: ox oy blur spread color`.
    pub fn shadow(&self, painter: &egui::Painter, rect: Rect, radius: f32, oy: f32, blur: f32, spread: f32, color: C) {
        if self.flat {
            return;
        }
        if let Some(mesh) = outer_shadow_mesh(rect, radius, oy, blur, spread, color) {
            painter.add(egui::Shape::mesh(mesh));
        }
    }

    /// `--shadow-soft`: 0 10px 30px -18px rgba(0,0,0,.6) (lighter in light mode).
    pub fn shadow_soft(&self, painter: &egui::Painter, rect: Rect, radius: f32) {
        let color = if self.pal.light { C::rgba(15, 23, 42, 0.35) } else { C::rgba(0, 0, 0, 0.6) };
        let spread = if self.pal.light { -20.0 } else { -18.0 };
        let (oy, blur) = if self.pal.light { (12.0, 26.0) } else { (10.0, 30.0) };
        self.shadow(painter, rect, radius, oy, blur, spread, color);
    }

    /// `--shadow`: 0 24px 60px -30px rgba(0,0,0,.85).
    pub fn shadow_big(&self, painter: &egui::Painter, rect: Rect, radius: f32) {
        if self.pal.light {
            self.shadow(painter, rect, radius, 24.0, 50.0, -34.0, C::rgba(15, 23, 42, 0.4));
        } else {
            self.shadow(painter, rect, radius, 24.0, 60.0, -30.0, C::rgba(0, 0, 0, 0.85));
        }
    }

    /// `.panel` background.
    pub fn panel(&mut self, ui: &Ui, rect: Rect) {
        self.shadow_soft(ui.painter(), rect, 16.0);
        let layers = [Layer::Linear(168.0, WHITE.alpha(0.032), WHITE.alpha(0.01))];
        let border = self.pal.stroke;
        self.bg(ui, rect, 16.0, &layers, Some(border));
    }

    /// A horizontal 1 px divider (`border-top: 1px solid var(--stroke)`).
    pub fn hline(&self, ui: &Ui, x0: f32, x1: f32, y: f32) {
        let ppp = ui.ctx().pixels_per_point();
        let y = (y * ppp).floor() / ppp + 0.5 / ppp;
        ui.painter().hline(x0..=x1, y, Stroke::new(1.0 / ppp * ppp.max(1.0).floor().max(1.0), self.pal.stroke.c32()));
    }

    pub fn icon(&mut self, ui: &Ui, icon: Icon, center: Pos2, size: f32, stroke: f32, color: C) {
        let painter = ui.painter().clone();
        self.icons.paint(ui.ctx(), &painter, icon, center, size, stroke, color.c32());
    }

    pub fn icon_on(&mut self, ctx: &egui::Context, painter: &egui::Painter, icon: Icon, center: Pos2, size: f32, stroke: f32, color: C) {
        self.icons.paint(ctx, painter, icon, center, size, stroke, color.c32());
    }

    /* ------------------------------ buttons ----------------------------- */

    pub fn btn_width(&self, ui: &Ui, icon: Option<Icon>, label: &str, small: bool) -> f32 {
        let fnt = if small { f(Face::Text, W::S600, 11.5) } else { f(Face::Text, W::S600, 12.5) };
        let pad = if small { 11.0 } else { 14.0 };
        let icon_w = match icon {
            Some(_) => (if small { 13.0 } else { 15.0 }) + if label.is_empty() { 0.0 } else { 8.0 },
            None => 0.0,
        };
        pad * 2.0 + icon_w + if label.is_empty() { 0.0 } else { self.width(ui, label, &fnt) } + 2.0
    }

    /// `.btn` (ghost / primary / danger), drawn into `rect`.
    pub fn btn(&mut self, ui: &mut Ui, rect: Rect, id: Id, kind: BtnKind, icon: Option<Icon>, label: &str, small: bool, enabled: bool) -> Response {
        let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
        let hovered = enabled && resp.hovered();
        let t = ui.ctx().animate_bool_with_time(id.with("h"), hovered, 0.16);
        let pressed = enabled && resp.is_pointer_button_down_on();
        let rect = if pressed { rect.translate(Vec2::new(0.0, 1.0)) } else { rect };
        let radius = if small { 8.0 } else { 10.0 };
        let p = self.pal.clone();
        let mut text_color = p.text;
        match kind {
            BtnKind::Primary => {
                self.shadow(ui.painter(), rect, radius, 10.0, 24.0, -12.0, p.accent.fade(0.9));
                let (top, bottom) = if t > 0.5 {
                    (p.accent.mix(0.62, WHITE), p.accent.mix(0.88, WHITE))
                } else {
                    (p.accent.mix(0.78, WHITE), p.accent)
                };
                self.bg(ui, rect, radius, &[Layer::Linear(180.0, top, bottom)], Some(WHITE.alpha(0.24)));
                // inset 0 1px 0 rgba(255,255,255,.45)
                let ppp = ui.ctx().pixels_per_point();
                ui.painter().hline(
                    (rect.left() + radius * 0.6)..=(rect.right() - radius * 0.6),
                    rect.top() + 1.0 + 0.5 / ppp,
                    Stroke::new(1.0, WHITE.alpha(0.45).c32()),
                );
                text_color = p.accent_contrast;
            }
            BtnKind::Danger => {
                let fill = p.red.fade(if t > 0.5 { 0.22 } else { 0.14 });
                self.bg(ui, rect, radius, &[Layer::Solid(fill)], Some(p.red.fade(0.38)));
                text_color = p.red.mix(0.45, p.text);
            }
            BtnKind::Ghost | BtnKind::DangerGhost | BtnKind::Plain => {
                let base = if matches!(kind, BtnKind::Plain) { p.panel } else { WHITE.alpha(0.02) };
                let (mut fill, mut border) = (base.lerp(p.panel2, t), p.stroke.lerp(p.stroke_strong, t));
                if matches!(kind, BtnKind::DangerGhost) {
                    text_color = p.red;
                    if hovered {
                        fill = p.red.fade(0.10);
                        border = p.red.fade(0.30);
                    }
                }
                self.bg(ui, rect, radius, &[Layer::Solid(fill)], Some(border));
            }
        }
        if !enabled {
            text_color = text_color.alpha(0.5);
        }
        let fnt = if small { f(Face::Text, W::S600, 11.5) } else { f(Face::Text, W::S600, 12.5) };
        let icon_size = if small { 13.0 } else { 15.0 };
        let label_w = if label.is_empty() { 0.0 } else { self.width(ui, label, &fnt) };
        let content = label_w + if icon.is_some() { icon_size + if label.is_empty() { 0.0 } else { 8.0 } } else { 0.0 };
        let mut x = rect.center().x - content / 2.0;
        if let Some(ic) = icon {
            self.icon(ui, ic, Pos2::new(x + icon_size / 2.0, rect.center().y), icon_size, 1.8, text_color);
            x += icon_size + 8.0;
        }
        if !label.is_empty() {
            self.text(ui, Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, label, &fnt, text_color);
        }
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /// `.icon-btn`: 28×28 (or `size`) transparent button with a 15 px icon.
    pub fn icon_btn(&mut self, ui: &mut Ui, rect: Rect, id: Id, icon: Icon, icon_size: f32, color: C, hover_color: C, hover_bg: C, radius: f32) -> Response {
        let resp = ui.interact(rect, id, Sense::click());
        let t = ui.ctx().animate_bool_with_time(id.with("h"), resp.hovered(), 0.15);
        if t > 0.0 {
            ui.painter().rect_filled(rect, radius, hover_bg.fade(t).c32());
        }
        self.icon(ui, icon, rect.center(), icon_size, 1.7, color.lerp(hover_color, t));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp
    }

    /* ------------------------------ switch ------------------------------ */

    /// `.switch` (40×22), `.switch.large` (48×26) or `.switch.tiny` (32×18).
    pub fn switch(&mut self, ui: &mut Ui, rect: Rect, id: Id, on: bool) -> bool {
        let resp = ui.interact(rect, id, Sense::click());
        let t = ui.ctx().animate_bool_with_time(id.with("on"), on, 0.22);
        let p = self.pal.clone();
        let h = rect.height();
        let radius = h / 2.0;
        let (knob, inset) = if h >= 26.0 { (20.0, 2.0) } else if h >= 22.0 { (16.0, 2.0) } else { (12.0, 2.0) };
        // off track
        if t < 1.0 {
            self.bg(ui, rect, radius, &[Layer::Solid(p.muted.fade(0.20))], Some(p.stroke));
        }
        if t > 0.0 {
            let glow = p.accent.fade(0.6 * t);
            self.shadow(ui.painter(), rect, radius, 0.0, 16.0, -4.0, glow);
            let a = p.accent.alpha(t);
            let b = p.accent2.alpha(t);
            self.bg(ui, rect, radius, &[Layer::Linear(90.0, a, b)], None);
        }
        let travel = rect.width() - knob - inset * 2.0 - 2.0;
        let cx = rect.left() + 1.0 + inset + knob / 2.0 + travel * ease(t);
        let off_knob = p.text.mix(0.72, p.bg);
        let knob_color = off_knob.lerp(p.accent_contrast, t);
        ui.painter().circle_filled(Pos2::new(cx, rect.center().y), knob / 2.0, knob_color.c32());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    }

    /* ---------------------------- segmented ---------------------------- */

    pub fn seg_width(&self, ui: &Ui, labels: &[&str], small: bool) -> f32 {
        let fnt = if small { f(Face::Text, W::S650, 10.5) } else { f(Face::Text, W::S650, 11.5) };
        let pad = if small { 9.0 } else { 11.0 };
        let mut w = 6.0 + 2.0;
        for (i, l) in labels.iter().enumerate() {
            w += self.width(ui, l, &fnt) + pad * 2.0;
            if i > 0 {
                w += 2.0;
            }
        }
        w
    }

    /// `.segmented`; `full` stretches the buttons evenly. Returns the clicked index.
    pub fn segmented(&mut self, ui: &mut Ui, rect: Rect, id: Id, labels: &[&str], active: Option<usize>, small: bool, full: bool) -> Option<usize> {
        let p = self.pal.clone();
        let bgc = if p.light { C::rgba(15, 23, 42, 0.045) } else { C::rgba(0, 0, 0, 0.2) };
        self.bg(ui, rect, 10.0, &[Layer::Solid(bgc)], Some(p.stroke));
        let fnt = if small { f(Face::Text, W::S650, 10.5) } else { f(Face::Text, W::S650, 11.5) };
        let pad = if small { 9.0 } else { 11.0 };
        let bh = if small { 23.0 } else { 26.0 };
        let inner = rect.shrink(4.0);
        let n = labels.len() as f32;
        let mut x = inner.left();
        let mut clicked = None;
        for (i, label) in labels.iter().enumerate() {
            let w = if full { (inner.width() - 2.0 * (n - 1.0)) / n } else { self.width(ui, label, &fnt) + pad * 2.0 };
            let b = Rect::from_min_size(Pos2::new(x, inner.center().y - bh / 2.0), Vec2::new(w, bh));
            let resp = ui.interact(b, id.with(i), Sense::click());
            let is_active = active == Some(i);
            if is_active {
                self.shadow(ui.painter(), b, 7.0, 5.0, 12.0, -7.0, C::rgba(0, 0, 0, 0.6));
                ui.painter().rect_filled(b, 7.0, p.panel2.c32());
                ui.painter().hline(b.left() + 4.0..=b.right() - 4.0, b.bottom() + 0.5, Stroke::new(1.0, WHITE.alpha(0.05).c32()));
            }
            let hover = resp.hovered();
            let color = if is_active || hover { p.text } else { p.muted };
            self.text(ui, b.center(), Align2::CENTER_CENTER, label, &fnt, color);
            if hover {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                clicked = Some(i);
            }
            x += w + 2.0;
        }
        clicked
    }

    /* ------------------------------ select ------------------------------ */

    pub fn select_width(&self, ui: &Ui, options: &[(&str, &str)]) -> f32 {
        // A native <select> is as wide as its widest option.
        let fnt = f(Face::Text, W::M500, 12.0);
        let widest = options.iter().map(|(_, l)| self.width(ui, l, &fnt)).fold(0.0, f32::max);
        (widest + 10.0 + 27.0 + 2.0).ceil()
    }

    /// `.select`: returns the chosen value when the user picks one.
    pub fn select(&mut self, ui: &mut Ui, rect: Rect, id: Id, options: &[(&str, &str)], current: &str, enabled: bool) -> Option<String> {
        let p = self.pal.clone();
        let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
        let open = self.open_select == Some(id);
        let bgc = if p.light { C::rgba(15, 23, 42, 0.035) } else { C::rgba(0, 0, 0, 0.16) };
        let border = if open { p.accent.fade(0.55) } else { p.stroke };
        if open {
            ui.painter().rect_stroke(rect.expand(1.5), 9.5, Stroke::new(3.0, p.accent.fade(0.12).c32()), StrokeKind::Middle);
        }
        self.bg(ui, rect, 8.0, &[Layer::Solid(bgc)], Some(border));
        let label = options.iter().find(|(v, _)| *v == current).map(|(_, l)| *l).unwrap_or(current);
        let fnt = f(Face::Text, W::M500, 12.0);
        self.text(ui, Pos2::new(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, label, &fnt, p.text);
        // The chevron is always #94a3b8 in the stylesheet.
        self.icon(ui, Icon::Chevron, Pos2::new(rect.right() - 8.0 - 6.5, rect.center().y), 13.0, 2.0, C::hex("#94a3b8"));
        if enabled && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if enabled && resp.clicked() {
            self.open_select = if open { None } else { Some(id) };
        }
        let mut picked = None;
        if self.open_select == Some(id) {
            let item_h = 26.0;
            let popup_w = rect.width().max(self.select_width(ui, options));
            let popup_h = options.len() as f32 * item_h + 8.0;
            let screen = ui.ctx().content_rect();
            let mut pos = Pos2::new(rect.left(), rect.bottom() + 4.0);
            if pos.y + popup_h > screen.bottom() - 8.0 {
                pos.y = rect.top() - 4.0 - popup_h;
            }
            let area = egui::Area::new(id.with("popup")).order(egui::Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
                let r = Rect::from_min_size(pos, Vec2::new(popup_w, popup_h));
                ui.allocate_rect(r, Sense::hover());
                self.shadow_big(ui.painter(), r, 8.0);
                self.bg(ui, r, 8.0, &[Layer::Solid(p.panel_solid)], Some(p.stroke_strong));
                for (i, (value, label)) in options.iter().enumerate() {
                    let ir = Rect::from_min_size(Pos2::new(r.left() + 4.0, r.top() + 4.0 + i as f32 * item_h), Vec2::new(r.width() - 8.0, item_h));
                    let ir_resp = ui.interact(ir, id.with(("opt", i)), Sense::click());
                    let selected = *value == current;
                    if ir_resp.hovered() {
                        ui.painter().rect_filled(ir, 5.0, p.accent.fade(0.16).c32());
                    } else if selected {
                        ui.painter().rect_filled(ir, 5.0, p.muted.fade(0.10).c32());
                    }
                    self.text(ui, Pos2::new(ir.left() + 8.0, ir.center().y), Align2::LEFT_CENTER, label, &fnt, p.text);
                    if ir_resp.clicked() {
                        picked = Some(value.to_string());
                    }
                }
            });
            let pressed_outside = ui.input(|i| i.pointer.any_pressed())
                && !area.response.rect.contains(ui.input(|i| i.pointer.interact_pos().unwrap_or_default()))
                && !rect.contains(ui.input(|i| i.pointer.interact_pos().unwrap_or_default()));
            if picked.is_some() || pressed_outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.open_select = None;
            }
        }
        picked.filter(|v| v != current)
    }

    /* ------------------------------ inputs ------------------------------ */

    /// `.input`: a single-line text field. Returns the response of the TextEdit.
    pub fn input(&mut self, ui: &mut Ui, rect: Rect, id: Id, value: &mut String, placeholder: &str, invalid: bool, mono: bool) -> Response {
        let p = self.pal.clone();
        let focused = ui.ctx().memory(|m| m.has_focus(id));
        let bgc = if p.light { C::rgba(15, 23, 42, 0.035) } else { C::rgba(0, 0, 0, 0.16) };
        let border = if invalid {
            p.red.fade(0.65)
        } else if focused {
            p.accent.fade(0.55)
        } else {
            p.stroke
        };
        if invalid || focused {
            let ring = if invalid { p.red.fade(0.12) } else { p.accent.fade(0.12) };
            ui.painter().rect_stroke(rect.expand(1.5), 9.5, Stroke::new(3.0, ring.c32()), StrokeKind::Middle);
        }
        self.bg(ui, rect, 8.0, &[Layer::Solid(bgc)], Some(border));
        let fnt = if mono { font(Face::Mono, W::R400, 12.0) } else { font(Face::Text, W::M500, 12.0) };
        let inner = Rect::from_min_max(Pos2::new(rect.left() + 10.0, rect.top()), Pos2::new(rect.right() - 8.0, rect.bottom()));
        let edit = egui::TextEdit::singleline(value)
            .id(id)
            .frame(egui::Frame::NONE)
            .font(fnt)
            .text_color(p.text.c32())
            .vertical_align(egui::Align::Center)
            .margin(egui::Margin::ZERO)
            .hint_text(egui::RichText::new(placeholder).color(p.dim.c32()))
            .desired_width(inner.width());
        ui.put(inner, edit)
    }

    /* ------------------------------- chips ------------------------------ */

    /// `.chip` (category / probe chips and the gateway chips).
    pub fn chip(&self, ui: &Ui, pos: Pos2, text: &str, color: C, bgc: C, h: f32, fnt: &Font) -> Rect {
        let w = self.width(ui, text, fnt) + 14.0;
        let rect = Rect::from_min_size(Pos2::new(pos.x, pos.y - h / 2.0), Vec2::new(w, h));
        ui.painter().rect_filled(rect, 6.0, bgc.c32());
        self.text(ui, Pos2::new(rect.left() + 7.0, rect.center().y), Align2::LEFT_CENTER, text, fnt, color);
        rect
    }

    /// `.check` (17×17 checkbox with label).
    pub fn check(&mut self, ui: &mut Ui, pos: Pos2, id: Id, on: bool, label: &str) -> bool {
        let p = self.pal.clone();
        let fnt = f(Face::Text, W::R400, 12.0);
        let w = 17.0 + 9.0 + self.width(ui, label, &fnt);
        let rect = Rect::from_min_size(Pos2::new(pos.x, pos.y - 8.5), Vec2::new(w, 17.0));
        let resp = ui.interact(rect, id, Sense::click());
        let bx = Rect::from_min_size(rect.min, Vec2::splat(17.0));
        if on {
            self.bg(ui, bx, 5.0, &[Layer::Linear(135.0, p.accent, p.accent2)], None);
            let c = p.accent_contrast.c32();
            let pts = [Pos2::new(bx.left() + 4.6, bx.top() + 8.8), Pos2::new(bx.left() + 7.3, bx.top() + 11.4), Pos2::new(bx.left() + 12.4, bx.top() + 5.6)];
            ui.painter().add(egui::Shape::line(pts.to_vec(), Stroke::new(2.0, c)));
        } else {
            self.bg(ui, bx, 5.0, &[Layer::Solid(p.muted.fade(0.08))], Some(p.stroke_strong));
        }
        self.text(ui, Pos2::new(bx.right() + 9.0, bx.center().y), Align2::LEFT_CENTER, label, &fnt, p.muted);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    }
}

pub fn ease(t: f32) -> f32 {
    // cubic-bezier(0.3, 0.7, 0.4, 1) is close to an ease-out.
    1.0 - (1.0 - t).powi(3)
}

pub fn font_id(face: Face, w: W, size: f32) -> FontId {
    font(face, w, size)
}

/// CSS `box-shadow` (outer): a Gaussian-blurred rounded rect that, like the
/// browser, is never painted underneath the element itself. That matters for
/// the translucent panels, whose shadow would otherwise show through them.
pub fn outer_shadow_mesh(rect: Rect, radius: f32, oy: f32, blur: f32, spread: f32, color: C) -> Option<egui::Mesh> {
    let s = rect.translate(Vec2::new(0.0, oy)).expand(spread);
    if s.width() <= 0.0 || s.height() <= 0.0 || color.a <= 0.0 || rect.width() < 1.0 || rect.height() < 1.0 {
        return None;
    }
    let sigma = (blur / 2.0).max(0.5);
    let rs = (radius + spread).max(0.0).min(s.width() / 2.0).min(s.height() / 2.0);
    let sc = s.center();
    let sh = Vec2::new(s.width() / 2.0, s.height() / 2.0);
    let sdf = |p: Pos2| {
        let q = Vec2::new((p.x - sc.x).abs() - sh.x + rs, (p.y - sc.y).abs() - sh.y + rs);
        Vec2::new(q.x.max(0.0), q.y.max(0.0)).length() + q.x.max(q.y).min(0.0) - rs
    };
    let alpha_at = |p: Pos2| color.a * 0.5 * erfc(sdf(p) / (sigma * std::f32::consts::SQRT_2));

    let re = radius.max(0.0).min(rect.width() / 2.0).min(rect.height() / 2.0);
    let centers = [
        (Pos2::new(rect.left() + re, rect.top() + re), 180.0f32),
        (Pos2::new(rect.right() - re, rect.top() + re), 270.0),
        (Pos2::new(rect.right() - re, rect.bottom() - re), 0.0),
        (Pos2::new(rect.left() + re, rect.bottom() - re), 90.0),
    ];
    // Straight edges are subdivided so the falloff near the corners stays accurate.
    let edge_len = [rect.width() - 2.0 * re, rect.height() - 2.0 * re, rect.width() - 2.0 * re, rect.height() - 2.0 * re];
    const CORNER_STEPS: usize = 8;
    let contour = |t: f32| -> Vec<Pos2> {
        let mut pts = vec![];
        for (k, (c, a0)) in centers.iter().enumerate() {
            let r = re + t;
            for j in 0..=CORNER_STEPS {
                let a = (a0 + 90.0 * j as f32 / CORNER_STEPS as f32).to_radians();
                pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
            }
            let (next, _) = centers[(k + 1) % 4];
            let end = *pts.last().unwrap();
            let dir = next - *c;
            let n = (edge_len[k] / 24.0).floor() as usize;
            for j in 1..=n {
                pts.push(end + dir * (j as f32 / (n + 1) as f32));
            }
        }
        pts
    };
    let reach = oy.abs() + spread.max(0.0) + 3.0 * sigma + 1.0;
    let mut ts = vec![0.0f32];
    let mut t = 1.0f32;
    while t < reach {
        ts.push(t);
        t = (t * 1.35).max(t + 1.5);
    }
    ts.push(reach);

    let mut mesh = egui::Mesh::default();
    let mut per = 0u32;
    for (i, t) in ts.iter().enumerate() {
        let ring = contour(*t);
        per = ring.len() as u32;
        for p in ring {
            mesh.colored_vertex(p, color.alpha(alpha_at(p).clamp(0.0, 1.0)).c32());
        }
        if i > 0 {
            let (a, b) = ((i as u32 - 1) * per, i as u32 * per);
            for j in 0..per {
                let k = (j + 1) % per;
                mesh.add_triangle(a + j, a + k, b + j);
                mesh.add_triangle(a + k, b + k, b + j);
            }
        }
    }
    let _ = per;
    Some(mesh)
}

/// Complementary error function (Abramowitz & Stegun 7.1.26, |err| < 1.5e-7).
fn erfc(x: f32) -> f32 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t * (0.254_829_6 + t * (-0.284_496_7 + t * (1.421_413_7 + t * (-1.453_152_1 + t * 1.061_405_4))));
    let erf = 1.0 - poly * (-z * z).exp();
    if x >= 0.0 { 1.0 - erf } else { 1.0 + erf }
}