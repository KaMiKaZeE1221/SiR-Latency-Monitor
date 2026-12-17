//! Colours and fonts. `Pal` holds the CSS custom properties of styles.css
//! (`--bg`, `--panel`, `--accent` ...) for the dark, light or custom palette,
//! computed exactly like `applyPaletteToDom` in the renderer.

use crate::settings_model::Settings;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use eframe::epaint::text::{FontTweak, VariationCoords};
use std::sync::Arc;

/// Straight (not premultiplied) RGBA in 0..=1, like CSS colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl C {
    pub const TRANSPARENT: C = C { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub fn rgb(r: u8, g: u8, b: u8) -> C {
        C { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
    }
    pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> C {
        C { a, ..C::rgb(r, g, b) }
    }
    pub fn hex(hex: &str) -> C {
        let (r, g, b) = crate::platform::parse_hex(hex);
        C::rgb(r, g, b)
    }
    pub fn alpha(self, a: f32) -> C {
        C { a: self.a * a, ..self }
    }
    /// `color-mix(in srgb, self p, other)` with CSS premultiplied semantics.
    pub fn mix(self, p: f32, other: C) -> C {
        let q = 1.0 - p;
        let a = self.a * p + other.a * q;
        if a <= 0.0 {
            return C::TRANSPARENT;
        }
        C {
            r: (self.r * self.a * p + other.r * other.a * q) / a,
            g: (self.g * self.a * p + other.g * other.a * q) / a,
            b: (self.b * self.a * p + other.b * other.a * q) / a,
            a,
        }
    }
    /// `color-mix(in srgb, self p, transparent)`.
    pub fn fade(self, p: f32) -> C {
        C { a: self.a * p, ..self }
    }
    /// Plain sRGB interpolation, used for animations between two states.
    pub fn lerp(self, other: C, t: f32) -> C {
        C {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
    /// Source-over composition of `self` onto an opaque `under`.
    pub fn over(self, under: C) -> C {
        let a = self.a + under.a * (1.0 - self.a);
        if a <= 0.0 {
            return C::TRANSPARENT;
        }
        C {
            r: (self.r * self.a + under.r * under.a * (1.0 - self.a)) / a,
            g: (self.g * self.a + under.g * under.a * (1.0 - self.a)) / a,
            b: (self.b * self.a + under.b * under.a * (1.0 - self.a)) / a,
            a,
        }
    }
    pub fn c32(self) -> Color32 {
        let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        Color32::from_rgba_unmultiplied(f(self.r), f(self.g), f(self.b), f(self.a))
    }
    pub fn hex_string(self) -> String {
        let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", f(self.r), f(self.g), f(self.b))
    }
    pub fn luminance(self) -> f32 {
        let ch = |s: f32| if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) };
        0.2126 * ch(self.r) + 0.7152 * ch(self.g) + 0.0722 * ch(self.b)
    }
}

impl From<C> for Color32 {
    fn from(c: C) -> Color32 {
        c.c32()
    }
}

pub const WHITE: C = C { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
pub const BLACK: C = C { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

/// The CSS custom properties.
#[derive(Clone, Debug, PartialEq)]
pub struct Pal {
    pub light: bool,
    pub bg: C,
    pub bg_soft: C,
    pub panel: C,
    pub panel_solid: C,
    pub panel2: C,
    pub stroke: C,
    pub stroke_strong: C,
    pub text: C,
    pub muted: C,
    pub dim: C,
    pub accent: C,
    pub accent2: C,
    pub accent_text: C,
    pub accent_soft: C,
    pub accent_contrast: C,
    pub green: C,
    pub amber: C,
    pub red: C,
    pub violet: C,
}

/// `DEFAULT_PALETTES` in app.js: (accent, bg, surface, text, muted, good, warn, bad).
pub const DEFAULT_DARK: [&str; 8] = ["#94a3b8", "#0a0b0d", "#14161a", "#e8eaed", "#9aa1ab", "#34d399", "#fbbf24", "#fb7185"];
pub const DEFAULT_LIGHT: [&str; 8] = ["#64748b", "#edeff2", "#ffffff", "#15181d", "#5c6572", "#059669", "#b45309", "#e11d48"];

impl Pal {
    pub fn dark() -> Pal {
        let muted = C::hex("#9aa1ab");
        Pal {
            light: false,
            bg: C::hex("#0a0b0d"),
            bg_soft: C::hex("#101216"),
            panel: C::rgba(255, 255, 255, 0.032),
            panel_solid: C::hex("#14161a"),
            panel2: C::hex("#1b1e23"),
            stroke: C::rgba(255, 255, 255, 0.075),
            stroke_strong: C::rgba(255, 255, 255, 0.16),
            text: C::hex("#e8eaed"),
            muted,
            dim: C::hex("#69727e"),
            accent: C::hex("#94a3b8"),
            accent2: C::hex("#cbd5e1"),
            accent_text: C::hex("#cbd5e1"),
            accent_soft: muted.fade(0.13),
            accent_contrast: C::hex("#0a0b0d"),
            green: C::hex("#34d399"),
            amber: C::hex("#fbbf24"),
            red: C::hex("#fb7185"),
            violet: C::hex("#a78bfa"),
        }
    }

    pub fn light() -> Pal {
        Pal {
            light: true,
            bg: C::hex("#edeff2"),
            bg_soft: C::hex("#e4e7ec"),
            panel: C::rgba(255, 255, 255, 0.62),
            panel_solid: C::hex("#ffffff"),
            panel2: C::hex("#f1f3f6"),
            stroke: C::rgba(15, 23, 42, 0.09),
            stroke_strong: C::rgba(15, 23, 42, 0.17),
            text: C::hex("#15181d"),
            muted: C::hex("#5c6572"),
            dim: C::hex("#838d9a"),
            accent: C::hex("#64748b"),
            accent2: C::hex("#475569"),
            accent_text: C::hex("#475569"),
            accent_soft: C::rgba(100, 116, 139, 0.12),
            accent_contrast: C::hex("#ffffff"),
            green: C::hex("#059669"),
            amber: C::hex("#b45309"),
            red: C::hex("#e11d48"),
            violet: C::hex("#7c3aed"),
        }
    }

    /// `applyPaletteToDom(palette)`; `light` still follows the theme attribute.
    pub fn custom(light: bool, p: [&str; 8]) -> Pal {
        let [accent, bg, surface, text, muted, good, warn, bad] = p.map(C::hex);
        let dark = bg.luminance() < 0.42;
        let mixh = |a: C, b: C, t: f32| a.lerp(b, t);
        let accent_text = if dark { mixh(accent, WHITE, 0.3) } else { mixh(accent, BLACK, 0.24) };
        let accent2 = mixh(accent, if dark { WHITE } else { BLACK }, if dark { 0.18 } else { 0.28 });
        // mixHex rounds every channel to an integer, like the hex strings in JS.
        let q = |c: C| C::hex(&c.hex_string());
        Pal {
            light,
            bg,
            bg_soft: q(mixh(bg, surface, 0.5)),
            panel: surface.alpha(if dark { 0.55 } else { 0.82 }),
            panel_solid: surface,
            panel2: q(mixh(surface, if dark { text } else { bg }, if dark { 0.06 } else { 0.34 })),
            stroke: text.alpha(if dark { 0.085 } else { 0.1 }),
            stroke_strong: text.alpha(if dark { 0.18 } else { 0.2 }),
            text,
            muted,
            dim: q(mixh(muted, bg, 0.35)),
            accent,
            accent2: q(accent2),
            accent_text: q(accent_text),
            accent_soft: accent.alpha(0.13),
            accent_contrast: if accent.luminance() > 0.45 { C::hex("#0a0b0d") } else { WHITE },
            green: good,
            amber: warn,
            red: bad,
            violet: q(accent2),
        }
    }

    pub fn from_settings(s: &Settings) -> Pal {
        let light = s.theme == "light";
        if crate::palette::custom_active(s) {
            let a = &s.appearance;
            Pal::custom(light, [&a.accent, &a.bg, &a.surface, &a.text, &a.muted, &a.good, &a.warn, &a.bad])
        } else if light {
            Pal::light()
        } else {
            Pal::dark()
        }
    }

    /// `readCssPalette()`: the eight editable colours of the current palette.
    pub fn editable(&self) -> [String; 8] {
        [self.accent, self.bg, self.panel_solid, self.text, self.muted, self.green, self.amber, self.red].map(|c| c.hex_string())
    }

    /// `rgba(255,255,255,a)` in dark mode; the light theme uses the same
    /// white overlays (the stylesheet does not switch them).
    pub fn white(&self, a: f32) -> C {
        WHITE.alpha(a)
    }
}

/* --------------------------------- fonts --------------------------------- */

/// Font weights used by the stylesheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum W {
    R400,
    M500,
    S600,
    S650,
    B700,
    B750,
}

/// "Segoe UI Variable Text" (body), "... Display" (h1/h2) and Cascadia (mono).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    Text,
    Display,
    Mono,
}

fn family_name(face: Face, w: W) -> String {
    format!("{face:?}-{w:?}")
}

pub fn font(face: Face, w: W, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(family_name(face, w).into()))
}

fn windows_font(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    std::fs::read(dir.join("Fonts").join(name)).ok()
}

fn weight_value(w: W) -> f32 {
    match w {
        W::R400 => 400.0,
        W::M500 => 500.0,
        W::S600 => 600.0,
        W::S650 => 650.0,
        W::B700 => 700.0,
        W::B750 => 750.0,
    }
}

/// Installs Segoe UI Variable at every weight the stylesheet uses (one face per
/// weight, all sharing the same font bytes), Cascadia Code for monospace, and
/// egui's bundled fonts as fallback for any missing glyph.
pub fn install_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    let fallback = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

    let leak = |bytes: Vec<u8>| -> &'static [u8] { Box::leak(bytes.into_boxed_slice()) };
    let variable = windows_font("SegUIVar.ttf").map(leak);
    let cascadia = windows_font("CascadiaCode.ttf").or_else(|| windows_font("CascadiaMono.ttf")).map(leak);
    let segoe = [
        (W::R400, "segoeui.ttf"),
        (W::M500, "seguisb.ttf"),
        (W::S600, "seguisb.ttf"),
        (W::S650, "seguisb.ttf"),
        (W::B700, "segoeuib.ttf"),
        (W::B750, "segoeuib.ttf"),
    ];
    let consolas = windows_font("consola.ttf").map(leak);

    for face in [Face::Text, Face::Display, Face::Mono] {
        for (w, static_file) in segoe {
            let key = family_name(face, w);
            let data = match face {
                Face::Mono => match cascadia.or(consolas) {
                    Some(bytes) => {
                        let mut tweak = FontTweak::default();
                        if cascadia.is_some() {
                            tweak.coords = VariationCoords::new([(b"wght", weight_value(w).min(700.0))]);
                        }
                        Some(FontData::from_static(bytes).tweak(tweak))
                    }
                    None => None,
                },
                _ => match variable {
                    Some(bytes) => {
                        let opsz = if face == Face::Display { 28.0 } else { 10.5 };
                        let tweak = FontTweak {
                            coords: VariationCoords::new([(b"wght", weight_value(w).min(700.0)), (b"opsz", opsz)]),
                            ..FontTweak::default()
                        };
                        Some(FontData::from_static(bytes).tweak(tweak))
                    }
                    None => windows_font(static_file).map(FontData::from_owned),
                },
            };
            let mut chain = vec![];
            if let Some(data) = data {
                defs.font_data.insert(key.clone(), Arc::new(data));
                chain.push(key.clone());
            }
            chain.extend(fallback.iter().cloned());
            defs.families.insert(FontFamily::Name(key.into()), chain);
        }
    }
    // Plain egui widgets (text edits) use the body face.
    if let Some(body) = defs.families.get(&FontFamily::Name(family_name(Face::Text, W::M500).into())).cloned() {
        defs.families.insert(FontFamily::Proportional, body);
    }
    if let Some(mono) = defs.families.get(&FontFamily::Name(family_name(Face::Mono, W::R400).into())).cloned() {
        defs.families.insert(FontFamily::Monospace, mono);
    }
    ctx.set_fonts(defs);
}

/// egui visuals that follow the palette (text edits, scroll bars, selection).
pub fn apply_visuals(ctx: &egui::Context, pal: &Pal) {
    let mut visuals = if pal.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    visuals.panel_fill = pal.bg.c32();
    visuals.window_fill = pal.panel_solid.c32();
    visuals.extreme_bg_color = Color32::TRANSPARENT;
    visuals.override_text_color = Some(pal.text.c32());
    visuals.selection.bg_fill = pal.accent.fade(0.3).c32();
    visuals.selection.stroke = egui::Stroke::new(1.0, pal.text.c32());
    visuals.text_cursor.stroke = egui::Stroke::new(1.5, pal.text.c32());
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, pal.stroke.c32());
    // Scroll bar thumb: color-mix(in srgb, var(--muted) 22%, transparent).
    visuals.widgets.inactive.bg_fill = pal.muted.fade(0.22).c32();
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, pal.muted.fade(0.22).c32());
    visuals.widgets.hovered.bg_fill = pal.muted.fade(0.38).c32();
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, pal.muted.fade(0.38).c32());
    visuals.widgets.active.bg_fill = pal.muted.fade(0.45).c32();
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, pal.muted.fade(0.45).c32());
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: false,
            bar_width: 4.0,
            bar_inner_margin: 3.0,
            bar_outer_margin: 0.0,
            ..egui::style::ScrollStyle::solid()
        };
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = egui::vec2(0.0, 0.0);
        style.spacing.button_padding = egui::vec2(0.0, 0.0);
        style.animation_time = 0.16;
    });
}
