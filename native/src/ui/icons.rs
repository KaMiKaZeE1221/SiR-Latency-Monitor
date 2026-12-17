//! The inline SVG icons of index.html / app.js, rasterised with resvg in white
//! and tinted when drawn (so one texture serves every colour and hover state).

use eframe::egui::{self, Color32, Pos2, Rect, TextureHandle, TextureOptions, Vec2};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Brand,
    Sidebar,
    Globe,
    Pause,
    Play,
    PlayCard,
    Minimize,
    Maximize,
    Restore,
    Close,
    NavOverview,
    NavTargets,
    NavLogging,
    NavSettings,
    Moon,
    Sun,
    EyeOff,
    Eye,
    Plus,
    TileWan,
    TileLoss,
    TileJitter,
    TileOnline,
    ChartOff,
    Refresh,
    Router,
    Download,
    Folder,
    TabMonitoring,
    TabAlerts,
    TabAppearance,
    TabWindow,
    TabWeb,
    TabAbout,
    Edit,
    Trash,
    Warn,
    Info,
    Chevron,
}

impl Icon {
    fn svg(self) -> (&'static str, &'static str) {
        // (viewBox size, inner markup)
        match self {
            Icon::Brand => ("32", r#"<path d="M3 18h5l3.2-8 4.6 15 3.6-11 2.1 4h6.5"/>"#),
            Icon::Sidebar => ("24", r#"<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M9.5 4.5v15"/>"#),
            Icon::Globe => ("24", r#"<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17"/><path d="M12 3.5c2.8 2.4 4.5 5.2 4.5 8.5s-1.7 6.1-4.5 8.5c-2.8-2.4-4.5-5.2-4.5-8.5s1.7-6.1 4.5-8.5z"/>"#),
            Icon::Pause => ("24", r#"<path d="M8 5v14M16 5v14"/>"#),
            Icon::Play => ("24", r#"<path d="M7 4.5v15l13-7.5z"/>"#),
            Icon::PlayCard => ("24", r#"<path d="M8 4.8v14.4L19.5 12z"/>"#),
            Icon::Minimize => ("24", r#"<path d="M5 12h14"/>"#),
            Icon::Maximize => ("24", r#"<rect x="6" y="6" width="12" height="12" rx="1"/>"#),
            Icon::Restore => ("24", r#"<path d="M8 8V6h10v10h-2"/><rect x="6" y="8" width="10" height="10" rx="1"/>"#),
            Icon::Close => ("24", r#"<path d="M6 6l12 12M18 6L6 18"/>"#),
            Icon::NavOverview => ("24", r#"<rect x="3.5" y="3.5" width="7" height="7" rx="2"/><rect x="13.5" y="3.5" width="7" height="7" rx="2"/><rect x="3.5" y="13.5" width="7" height="7" rx="2"/><rect x="13.5" y="13.5" width="7" height="7" rx="2"/>"#),
            Icon::NavTargets => ("24", r#"<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="3.5"/><path d="M12 1.8v3M12 19.2v3M1.8 12h3M19.2 12h3"/>"#),
            Icon::NavLogging => ("24", r#"<path d="M6 3.5h8l4 4v13H6z"/><path d="M14 3.5v4h4M9 12h6M9 16h6"/>"#),
            Icon::NavSettings => ("24", r#"<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/>"#),
            Icon::Moon => ("24", r#"<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5z"/>"#),
            Icon::Sun => ("24", r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M19.1 4.9l-1.8 1.8M6.7 17.3l-1.8 1.8"/>"#),
            Icon::EyeOff => ("24", r#"<path d="M2.5 12S6 5.8 12 5.8 21.5 12 21.5 12 18 18.2 12 18.2 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/><path d="M4.2 4.2l15.6 15.6"/>"#),
            Icon::Eye => ("24", r#"<path d="M2.5 12S6 5.8 12 5.8 21.5 12 21.5 12 18 18.2 12 18.2 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="3"/>"#),
            Icon::Plus => ("24", r#"<path d="M12 5v14M5 12h14"/>"#),
            Icon::TileWan => ("24", r#"<path d="M3 12h4l2.5-6 4 12 2.5-6h5"/>"#),
            Icon::TileLoss => ("24", r#"<path d="M4 15l5-6 4 4 3-5 4 7"/><circle cx="12" cy="18.5" r="1.5"/>"#),
            Icon::TileJitter => ("24", r#"<path d="M3 9h3l2 7 3-11 3 13 2-9h5"/>"#),
            Icon::TileOnline => ("24", r#"<circle cx="12" cy="12" r="8.5"/><path d="M8 12.5l2.5 2.5L16 9.5"/>"#),
            Icon::ChartOff => ("24", r#"<path d="M3 17l5-6 4 4 3-5 6 7"/><path d="M3 21h18"/>"#),
            Icon::Refresh => ("24", r#"<path d="M20 11a8 8 0 1 0-2.3 6.3"/><path d="M20 4v7h-7"/>"#),
            Icon::Router => ("24", r#"<rect x="3" y="14" width="18" height="7" rx="2"/><path d="M7 17.5h.01M11 17.5h.01"/><path d="M12 14V7"/><path d="M8.5 7a5 5 0 0 1 7 0"/><path d="M5.5 4a9 9 0 0 1 13 0"/>"#),
            Icon::Download => ("24", r#"<path d="M12 3v12M8 11l4 4 4-4"/><path d="M5 17v3h14v-3"/>"#),
            Icon::Folder => ("24", r#"<path d="M3.5 7.5h6l2 2h9v9.5h-17z"/><path d="M3.5 7.5V5h6l2 2"/>"#),
            Icon::TabMonitoring => ("24", r#"<path d="M3 13h4l2.5-6 4 12 2.5-6h5"/>"#),
            Icon::TabAlerts => ("24", r#"<path d="M18 8a6 6 0 1 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9"/><path d="M10 21h4"/>"#),
            Icon::TabAppearance => ("24", r#"<path d="M12 3a9 9 0 1 0 0 18h1.4a2.4 2.4 0 0 0 0-4.8H12a2.2 2.2 0 0 1 0-4.4h4.2a5.8 5.8 0 0 0 0-11.6"/><circle cx="7.5" cy="10.5" r=".7"/><circle cx="9.5" cy="6.5" r=".7"/><circle cx="14.5" cy="6.5" r=".7"/>"#),
            Icon::TabWindow => ("24", r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 8h18"/>"#),
            Icon::TabWeb => ("24", r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a15 15 0 0 1 0 18a15 15 0 0 1 0-18"/>"#),
            Icon::TabAbout => ("24", r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v6"/><path d="M12 7.5h.01"/>"#),
            Icon::Edit => ("24", r#"<path d="M4 20h4L18.5 9.5a2.1 2.1 0 0 0-3-3L5 17v3z"/><path d="M13.5 6.5l3 3"/>"#),
            Icon::Trash => ("24", r#"<path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13"/><path d="M10 11v5M14 11v5"/>"#),
            Icon::Warn => ("24", r#"<path d="M12 3.5L21 20H3z"/><path d="M12 9.5v5M12 17.2v.1"/>"#),
            Icon::Info => ("24", r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 7.8v.1"/>"#),
            Icon::Chevron => ("24", r#"<path d="M6 9l6 6 6-6"/>"#),
        }
    }
}

#[derive(Default)]
pub struct Icons {
    cache: HashMap<(Icon, u32, u32), TextureHandle>,
}

impl Icons {
    /// Draws `icon` centred in `rect` at `size` CSS pixels, tinted `color`.
    pub fn paint(&mut self, ctx: &egui::Context, painter: &egui::Painter, icon: Icon, center: Pos2, size: f32, stroke: f32, color: Color32) {
        if color.a() == 0 {
            return;
        }
        let ppp = ctx.pixels_per_point();
        let px = (size * ppp).round().max(1.0) as u32;
        let key = (icon, px, (stroke * 100.0).round() as u32);
        let texture = self.cache.entry(key).or_insert_with(|| {
            let image = rasterize(icon, px, stroke);
            ctx.load_texture(format!("icon-{icon:?}-{px}-{stroke}"), image, TextureOptions::LINEAR)
        });
        let side = px as f32 / ppp;
        // Snap to the pixel grid so the 1.6 px strokes stay crisp.
        let min = Pos2::new(((center.x - side / 2.0) * ppp).round() / ppp, ((center.y - side / 2.0) * ppp).round() / ppp);
        let rect = Rect::from_min_size(min, Vec2::splat(side));
        painter.image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), color);
    }
}

fn rasterize(icon: Icon, px: u32, stroke: f32) -> egui::ColorImage {
    let (view, inner) = icon.svg();
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {view} {view}" fill="none" stroke="#ffffff" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"##
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px).expect("pixmap");
    if let Ok(tree) = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()) {
        let scale = px as f32 / tree.size().width();
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    }
    egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], pixmap.data())
}
