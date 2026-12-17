//! Host modal, confirm dialog and toasts.

use super::icons::Icon;
use super::kit::{f, fl, BtnKind, Layer};
use super::theme::{Face, C, W};
use super::{lh, App, ColorTarget};
use crate::core::Tone;
use crate::settings_model::HOST_COLORS;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};
use serde_json::json;

const TOAST_LIFE: f64 = 4.6;
const TOAST_OUT: f64 = 0.26;

impl App {
    pub(super) fn overlays(&mut self, ui: &mut Ui, full: Rect) {
        self.toasts_ui(ui, full);
        if self.host_modal.is_some() {
            self.host_modal_ui(ui, full);
        }
        if self.confirm.is_some() {
            self.confirm_ui(ui, full);
        }
    }

    /// `.overlay`: dimmed backdrop on its own layer. Returns (ui, clicked backdrop, fade).
    fn backdrop(&mut self, ui: &mut Ui, full: Rect, name: &str, born: f64) -> (Ui, bool, f32) {
        let ctx = ui.ctx().clone();
        let layer = egui::LayerId::new(egui::Order::Foreground, Id::new(name));
        let mut o = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(full));
        o.set_clip_rect(full);
        let now = ctx.input(|i| i.time);
        let fade = ((now - born) / 0.16).clamp(0.0, 1.0) as f32;
        if fade < 1.0 {
            ctx.request_repaint();
        }
        let p = &self.kit.pal;
        o.painter().rect_filled(full, 0.0, p.bg.fade(0.74 * fade).c32());
        let resp = o.interact(full, Id::new(name).with("backdrop"), Sense::click());
        (o, resp.clicked(), fade)
    }

    /// The modal card: shadow, panel, entrance animation. Returns its rect.
    fn modal_frame(&mut self, o: &mut Ui, full: Rect, width: f32, height: f32, born: f64) -> (Rect, Id) {
        let ctx = o.ctx().clone();
        let p = self.kit.pal.clone();
        let w = width.min(full.width() - 48.0);
        let now = ctx.input(|i| i.time);
        let t = super::kit::ease(((now - born) / 0.22).clamp(0.0, 1.0) as f32);
        if t < 1.0 {
            ctx.request_repaint();
        }
        let center = full.center() + Vec2::new(0.0, 10.0 * (1.0 - t));
        let scale = 0.985 + 0.015 * t;
        let r = Rect::from_center_size(center, Vec2::new(w * scale, height * scale));
        let id = Id::new(("modal", born.to_bits()));
        // Block clicks from reaching the backdrop.
        let _ = o.interact(r, id.with("card"), Sense::click());
        o.multiply_opacity(t);
        self.kit.shadow(o.painter(), r, 18.0, 44.0, 110.0, -34.0, C::rgba(0, 0, 0, 0.8));
        o.painter().rect_filled(r, 18.0, p.panel_solid.c32());
        o.painter().rect_stroke(r, 18.0, Stroke::new(1.0, p.stroke_strong.c32()), egui::StrokeKind::Inside);
        (Rect::from_min_size(r.min, Vec2::new(w, height)), id)
    }

    /* ------------------------------ host modal ----------------------------- */

    fn host_modal_ui(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let Some(m) = self.host_modal.as_ref() else { return };
        let born = m.born;
        let editing = m.editing.is_some();
        let tcp = m.mode == "tcp";
        let has_error = m.error.is_some();

        // Height
        let field_label = lh(9.5) + 6.0;
        let mut h = 1.0 + 22.0;
        h += lh(9.5) + 2.0 + lh(19.0) + 17.0;
        h += field_label + 38.0 + 14.0;
        h += field_label + 38.0 + if has_error { 6.0 + lh(10.5) } else { 0.0 } + 14.0;
        h += field_label + 34.0 + 14.0;
        if tcp {
            h += field_label + 38.0 + 6.0 + lh(10.0) + 14.0;
        }
        h += field_label + 30.0 + 14.0;
        h += 3.0 + 17.0 + 18.0;
        h += 4.0 + 1.0 + 14.0 + 36.0;
        h += 22.0 + 1.0;

        let (mut o, backdrop_clicked, _) = self.backdrop(ui, full, "host-overlay", born);
        let (card, _) = self.modal_frame(&mut o, full, 486.0, h, born);
        let x0 = card.left() + 23.0;
        let x1 = card.right() - 23.0;
        let mut y = card.top() + 23.0;

        // Head
        let ef = fl(Face::Text, W::B750, 9.5, 0.1);
        self.kit.text(&o, Pos2::new(x0, y + lh(9.5) / 2.0), Align2::LEFT_CENTER, if editing { "EXISTING TARGET" } else { "NEW TARGET" }, &ef, p.dim);
        let h2 = fl(Face::Display, W::S650, 19.0, -0.025);
        self.kit.text(&o, Pos2::new(x0, y + lh(9.5) + 2.0 + lh(19.0) / 2.0), Align2::LEFT_CENTER, if editing { "Edit target" } else { "Add target" }, &h2, p.text);
        let close = Rect::from_min_size(Pos2::new(x1 - 30.0, y), Vec2::splat(30.0));
        let mut close_now = backdrop_clicked;
        if self.kit.icon_btn(&mut o, close, Id::new("host-close"), Icon::Close, 15.0, p.muted, p.text, p.muted.fade(0.12), 8.0).clicked() {
            close_now = true;
        }
        y += lh(9.5) + 2.0 + lh(19.0) + 17.0;

        let lf = fl(Face::Text, W::B750, 9.5, 0.085);
        let field_head = |app: &App, o: &Ui, y: f32, label: &str| {
            app.kit.text(o, Pos2::new(x0, y + lh(9.5) / 2.0), Align2::LEFT_CENTER, label, &lf, p.dim);
        };

        let mut m = self.host_modal.take().unwrap();
        let focus_pending = m.focus_pending && ctx.input(|i| i.time) - born > 0.06;

        // Label
        field_head(self, &o, y, "LABEL");
        y += field_label;
        let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(x1 - x0, 38.0));
        let resp = self.kit.input(&mut o, r, Id::new("f-label"), &mut m.label, "e.g. Office router", false, false);
        if m.label.chars().count() > 60 {
            m.label = m.label.chars().take(60).collect();
        }
        if focus_pending && editing {
            resp.request_focus();
        }
        y += 38.0 + 14.0;

        // Address
        field_head(self, &o, y, "ADDRESS");
        y += field_label;
        let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(x1 - x0, 38.0));
        let resp = self.kit.input(&mut o, r, Id::new("f-address"), &mut m.address, "192.168.1.1 or example.com", m.error.is_some(), false);
        if focus_pending && !editing {
            resp.request_focus();
        }
        if focus_pending {
            m.focus_pending = false;
        }
        y += 38.0;
        if let Some(err) = &m.error {
            self.kit.text(&o, Pos2::new(x0, y + 6.0 + lh(10.5) / 2.0), Align2::LEFT_CENTER, err, &f(Face::Text, W::R400, 10.5), p.red);
            y += 6.0 + lh(10.5);
        }
        y += 14.0;

        // Category + probe type
        let half = (x1 - x0 - 12.0) / 2.0;
        field_head(self, &o, y, "CATEGORY");
        self.kit.text(&o, Pos2::new(x0 + half + 12.0, y + lh(9.5) / 2.0), Align2::LEFT_CENTER, "PROBE TYPE", &lf, p.dim);
        y += field_label;
        let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(half, 34.0));
        let cat = if m.category == "wan" { 1 } else { 0 };
        if let Some(i) = self.kit.segmented(&mut o, r, Id::new("f-category"), &["Local", "WAN"], Some(cat), false, true) {
            m.category = if i == 1 { "wan".into() } else { "local".into() };
        }
        let r = Rect::from_min_size(Pos2::new(x0 + half + 12.0, y), Vec2::new(half, 34.0));
        let mode = if m.mode == "tcp" { 1 } else { 0 };
        if let Some(i) = self.kit.segmented(&mut o, r, Id::new("f-mode"), &["ICMP", "TCP"], Some(mode), false, true) {
            m.mode = if i == 1 { "tcp".into() } else { "icmp".into() };
        }
        y += 34.0 + 14.0;

        // Port
        if tcp {
            field_head(self, &o, y, "TCP PORT");
            y += field_label;
            let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(x1 - x0, 38.0));
            self.kit.input(&mut o, r, Id::new("f-port"), &mut m.port, "", false, false);
            m.port.retain(|c| c.is_ascii_digit());
            y += 38.0 + 6.0;
            self.kit.text(&o, Pos2::new(x0, y + lh(10.0) / 2.0), Align2::LEFT_CENTER, "A refused connection still measures the round trip.", &f(Face::Text, W::R400, 10.0), p.dim);
            y += lh(10.0) + 14.0;
        }

        // Colour
        field_head(self, &o, y, "COLOUR");
        y += field_label;
        let cy = y + 15.0;
        let mut x = x0;
        let is_custom = !HOST_COLORS.iter().any(|c| c.eq_ignore_ascii_case(&m.color));
        for (i, color) in HOST_COLORS.iter().enumerate() {
            let r = Rect::from_center_size(Pos2::new(x + 12.5, cy), Vec2::splat(25.0));
            let id = Id::new(("swatch", i));
            let resp = o.interact(r, id, Sense::click());
            let t = ctx.animate_bool_with_time(id.with("h"), resp.hovered(), 0.12);
            let rr = Rect::from_center_size(r.center(), r.size() * (1.0 + 0.12 * t));
            let c = C::hex(color);
            let active = m.color.eq_ignore_ascii_case(color);
            if active {
                o.painter().rect_stroke(rr.expand(1.5), 9.5, Stroke::new(3.0, c.fade(0.28).c32()), egui::StrokeKind::Middle);
            }
            o.painter().rect_filled(rr, 8.0, c.c32());
            if active {
                o.painter().rect_stroke(rr, 8.0, Stroke::new(2.0, p.text.c32()), egui::StrokeKind::Inside);
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.on_hover_text(*color).clicked() {
                m.color = color.to_string();
            }
            x += 25.0 + 8.0;
        }
        // Custom picker
        let cf = f(Face::Text, W::S650, 10.5);
        let pw = 1.0 + 5.0 + 22.0 + 7.0 + self.kit.width(&o, "Custom", &cf) + 9.0 + 1.0;
        let pr = Rect::from_min_size(Pos2::new(x - 8.0 + 10.0, cy - 15.0), Vec2::new(pw, 30.0));
        let resp = o.interact(pr, Id::new("f-color-pick"), Sense::click());
        let hovered = resp.hovered();
        if is_custom {
            o.painter().rect_stroke(pr.expand(1.5), 10.5, Stroke::new(3.0, p.accent_soft.c32()), egui::StrokeKind::Middle);
        }
        let border = if is_custom { p.accent } else if hovered { p.stroke_strong } else { p.stroke };
        o.painter().rect_stroke(pr, 9.0, Stroke::new(1.0, border.c32()), egui::StrokeKind::Inside);
        let sw = Rect::from_min_size(Pos2::new(pr.left() + 6.0, cy - 11.0), Vec2::splat(22.0));
        let swatch_color = if m.color.starts_with('#') && m.color.len() == 7 { m.color.clone() } else { HOST_COLORS[0].to_string() };
        o.painter().rect_filled(sw, 6.0, C::hex(&swatch_color).c32());
        o.painter().rect_stroke(sw, 6.0, Stroke::new(1.0, p.stroke_strong.c32()), egui::StrokeKind::Inside);
        self.kit.text(&o, Pos2::new(sw.right() + 7.0, cy), Align2::LEFT_CENTER, "Custom", &cf, if is_custom || hovered { p.text } else { p.muted });
        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.on_hover_text("Pick any colour").clicked() {
            self.pick_color(ColorTarget::Host, swatch_color);
        }
        y += 30.0 + 14.0;

        // Enabled check
        y += 3.0;
        if self.kit.check(&mut o, Pos2::new(x0, y + 8.5), Id::new("f-enabled"), m.enabled, "Monitor this target immediately") {
            m.enabled = !m.enabled;
        }
        y += 17.0 + 18.0;

        // Foot
        y += 4.0;
        self.kit.hline(&o, x0, x1, y);
        y += 1.0 + 14.0;
        let save_label = if editing { "Save changes" } else { "Add target" };
        let sw_ = self.kit.btn_width(&o, None, save_label, false);
        let cw = self.kit.btn_width(&o, None, "Cancel", false);
        let save = Rect::from_min_size(Pos2::new(x1 - sw_, y), Vec2::new(sw_, 36.0));
        let cancel = Rect::from_min_size(Pos2::new(save.left() - 9.0 - cw, y), Vec2::new(cw, 36.0));
        if self.kit.btn(&mut o, cancel, Id::new("host-cancel"), BtnKind::Ghost, None, "Cancel", false, true).clicked() {
            close_now = true;
        }
        let mut submit = self.kit.btn(&mut o, save, Id::new("host-save"), BtnKind::Primary, None, save_label, false, true).clicked();
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && self.confirm.is_none() {
            submit = true;
        }

        if close_now {
            self.host_modal = None;
            return;
        }
        if submit {
            if let Some(err) = self.save_host(&mut m, &ctx) {
                m.error = Some(err);
                ctx.memory_mut(|mem| mem.request_focus(Id::new("f-address")));
                self.host_modal = Some(m);
            } else {
                self.host_modal = None;
            }
            return;
        }
        self.host_modal = Some(m);
    }

    /// `saveHostFromModal`; returns an error message for the address field.
    fn save_host(&mut self, m: &mut super::HostModal, ctx: &egui::Context) -> Option<String> {
        let address = m.address.trim().to_string();
        if address.is_empty() {
            return Some("Enter an IP address or hostname.".into());
        }
        if address.chars().any(char::is_whitespace) {
            return Some("Addresses cannot contain spaces.".into());
        }
        if address.len() > 253 {
            return Some("That address is too long.".into());
        }
        let tcp = m.mode == "tcp";
        let port = if tcp { m.port.trim().parse::<f64>().ok().filter(|v| *v != 0.0).unwrap_or(443.0).clamp(1.0, 65535.0) as u16 } else { 443 };
        let label = if m.label.trim().is_empty() { address.clone() } else { m.label.trim().to_string() };
        let payload = json!({
            "label": label,
            "address": address,
            "category": if m.category == "wan" { "wan" } else { "local" },
            "mode": if tcp { "tcp" } else { "icmp" },
            "port": port,
            "color": m.color,
            "enabled": m.enabled,
        });
        let result = match &m.editing {
            Some(id) => self.core.update_host(id, payload),
            None => self.core.add_host(payload),
        };
        match result {
            Ok(()) => {
                // Pick up the new settings right away so the new target shows.
                self.sync_settings(ctx);
                let title = if m.editing.is_some() { "Target updated" } else { "Target added" };
                self.toast(title, format!("{label} · {address}"), Tone::Info, ctx);
                None
            }
            Err(err) => Some(err),
        }
    }

    /* -------------------------------- confirm ------------------------------ */

    fn confirm_ui(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        let p = self.kit.pal.clone();
        let Some(c) = self.confirm.as_ref() else { return };
        let (title, text, ok_label, danger, born) = (c.title.clone(), c.text.clone(), c.ok_label.clone(), c.danger, c.born);
        let width = 400.0f32.min(full.width() - 48.0);
        let pf = f(Face::Text, W::R400, 12.0);
        let text_h = self.kit.para_height(ui, &text, &pf, width - 46.0, 1.55);
        let h = 1.0 + 22.0 + lh(17.0) + 6.0 + text_h + 4.0 + 1.0 + 14.0 + 36.0 + 22.0 + 1.0;
        let (mut o, backdrop_clicked, _) = self.backdrop(ui, full, "confirm-overlay", born);
        let (card, _) = self.modal_frame(&mut o, full, 400.0, h, born);
        let x0 = card.left() + 23.0;
        let x1 = card.right() - 23.0;
        let mut y = card.top() + 23.0;
        let h2 = fl(Face::Display, W::S650, 17.0, -0.025);
        self.kit.text_clip(&o, Pos2::new(x0, y + lh(17.0) / 2.0), Align2::LEFT_CENTER, &title, &h2, p.text, x1 - x0);
        y += lh(17.0) + 6.0;
        y += self.kit.para(&o, Pos2::new(x0, y), &text, &pf, p.muted, x1 - x0, 1.55);
        y += 4.0;
        self.kit.hline(&o, x0, x1, y);
        y += 1.0 + 14.0;
        let ow = self.kit.btn_width(&o, None, &ok_label, false);
        let cw = self.kit.btn_width(&o, None, "Cancel", false);
        let ok = Rect::from_min_size(Pos2::new(x1 - ow, y), Vec2::new(ow, 36.0));
        let cancel = Rect::from_min_size(Pos2::new(ok.left() - 9.0 - cw, y), Vec2::new(cw, 36.0));
        let cancelled = self.kit.btn(&mut o, cancel, Id::new("confirm-cancel"), BtnKind::Ghost, None, "Cancel", false, true).clicked();
        let kind = if danger { BtnKind::Danger } else { BtnKind::Primary };
        let mut confirmed = self.kit.btn(&mut o, ok, Id::new("confirm-ok"), kind, None, &ok_label, false, true).clicked();
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && ctx.input(|i| i.time) - born > 0.05 {
            confirmed = true;
        }
        if confirmed {
            self.resolve_confirm(true, &ctx);
        } else if cancelled || backdrop_clicked {
            self.resolve_confirm(false, &ctx);
        }
    }

    /* -------------------------------- toasts ------------------------------- */

    fn toasts_ui(&mut self, ui: &mut Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        self.toasts.retain(|t| now - t.born < TOAST_LIFE + TOAST_OUT);
        if self.toasts.is_empty() {
            return;
        }
        let p = self.kit.pal.clone();
        let layer = egui::LayerId::new(egui::Order::Tooltip, Id::new("toasts"));
        let mut o = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(full));
        let width = 340.0f32.min(full.width() - 36.0);
        let x1 = full.right() - 18.0;
        let x0 = x1 - width;
        let tf = f(Face::Text, W::S650, 11.5);
        let mf = f(Face::Text, W::R400, 10.5);
        let text_w = width - 2.0 - 28.0 - 26.0 - 10.0;
        // Measure, then stack upward from the bottom (newest last = lowest).
        let heights: Vec<f32> = self
            .toasts
            .iter()
            .map(|t| {
                let mh = if t.message.is_empty() { lh(10.5) } else { self.kit.para_height(&o, &t.message, &mf, text_w, 1.45) };
                let copy = lh(11.5) + 1.0 + mh;
                2.0 + 24.0 + copy.max(26.0)
            })
            .collect();
        let mut bottom = full.bottom() - 18.0;
        for (i, t) in self.toasts.iter().enumerate().rev() {
            let h = heights[i];
            let age = now - t.born;
            let (alpha, dx) = if age < 0.25 {
                let k = super::kit::ease((age / 0.25) as f32);
                (k, 18.0 * (1.0 - k))
            } else if age > TOAST_LIFE {
                let k = ((age - TOAST_LIFE) / 0.2).clamp(0.0, 1.0) as f32;
                (1.0 - k, 18.0 * k)
            } else {
                (1.0, 0.0)
            };
            let r = Rect::from_min_max(Pos2::new(x0 + dx, bottom - h), Pos2::new(x1 + dx, bottom));
            let mut tu = o.new_child(UiBuilder::new().max_rect(r.expand(80.0)));
            tu.multiply_opacity(alpha);
            self.kit.shadow_big(tu.painter(), r, 12.0);
            self.kit.bg(&tu, r, 12.0, &[Layer::Solid(p.panel_solid.fade(0.94))], Some(p.stroke_strong));
            let _ = tu.interact(r, Id::new(("toast", t.born.to_bits())), Sense::hover());
            let (ic, ibg, icon) = match t.tone {
                Tone::Info => (p.accent_text, p.accent_soft, Icon::Info),
                Tone::Warn => (p.amber, p.amber.fade(0.12), Icon::Warn),
                Tone::Danger => (p.red, p.red.fade(0.12), Icon::Warn),
            };
            let ib = Rect::from_min_size(Pos2::new(r.left() + 15.0, r.top() + 13.0), Vec2::splat(26.0));
            tu.painter().rect_filled(ib, 8.0, ibg.c32());
            self.kit.icon(&tu, icon, ib.center(), 14.0, 1.8, ic);
            let tx = ib.right() + 10.0;
            self.kit.text_clip(&tu, Pos2::new(tx, r.top() + 13.0 + lh(11.5) / 2.0), Align2::LEFT_CENTER, &t.title, &tf, p.text, text_w);
            if !t.message.is_empty() {
                self.kit.para(&tu, Pos2::new(tx, r.top() + 13.0 + lh(11.5) + 1.0), &t.message, &mf, p.muted, text_w, 1.45);
            }
            bottom -= h + 9.0;
        }
    }
}
