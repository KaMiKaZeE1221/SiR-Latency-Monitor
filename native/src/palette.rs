fn parse_hex(color: &str) -> (f64,f64,f64) {
    let mut v = color.trim().to_string();
    if v.len()==4 && v.starts_with('#') {
        let c: Vec<char> = v.chars().collect();
        v = format!("#{}{}{}{}{}{}", c[1],c[1],c[2],c[2],c[3],c[3]);
    }
    if v.len()==7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        let n = u32::from_str_radix(&v[1..], 16).unwrap_or(0x94a3b8);
        return (((n>>16)&255) as f64, ((n>>8)&255) as f64, (n&255) as f64);
    }
    (148.0,163.0,184.0)
}
fn clamp(n:f64)->u8 { n.round().max(0.0).min(255.0) as u8 }
fn to_hex(r:f64,g:f64,b:f64)->String { format!("#{:02x}{:02x}{:02x}", clamp(r),clamp(g),clamp(b)) }
fn mix_hex(base:&str,tint:&str,amount:f64)->String {
    let (r1,g1,b1)=parse_hex(base); let (r2,g2,b2)=parse_hex(tint);
    to_hex(r1+(r2-r1)*amount, g1+(g2-g1)*amount, b1+(b2-b1)*amount)
}
fn with_alpha(color:&str,alpha:f64)->String {
    let (r,g,b)=parse_hex(color); format!("rgba({}, {}, {}, {})", r as u8, g as u8, b as u8, alpha)
}
fn luminance(color:&str)->f64 {
    let (r,g,b)=parse_hex(color);
    let chan = [r,g,b].map(|v| { let s=v/255.0; if s<=0.03928 { s/12.92 } else { ((s+0.055)/1.055).powf(2.4) } });
    0.2126*chan[0]+0.7152*chan[1]+0.0722*chan[2]
}
use crate::settings_model::Appearance;
use std::collections::BTreeMap;

pub fn palette_vars(p: &Appearance) -> BTreeMap<String,String> {
    let accent = to_hex(parse_hex(&p.accent).0,parse_hex(&p.accent).1,parse_hex(&p.accent).2);
    let bg = to_hex(parse_hex(&p.bg).0,parse_hex(&p.bg).1,parse_hex(&p.bg).2);
    let surface = to_hex(parse_hex(&p.surface).0,parse_hex(&p.surface).1,parse_hex(&p.surface).2);
    let text = to_hex(parse_hex(&p.text).0,parse_hex(&p.text).1,parse_hex(&p.text).2);
    let muted = to_hex(parse_hex(&p.muted).0,parse_hex(&p.muted).1,parse_hex(&p.muted).2);
    let dark = luminance(&bg) < 0.42;
    let accent_text = if dark { mix_hex(&accent, "#ffffff", 0.3) } else { mix_hex(&accent, "#000000", 0.24) };
    let accent2 = mix_hex(&accent, if dark { "#ffffff" } else { "#000000" }, if dark { 0.18 } else { 0.28 });
    let dim = mix_hex(&muted, &bg, 0.35);
    let mut m = BTreeMap::new();
    m.insert("--bg".into(), bg.clone());
    m.insert("--bg-soft".into(), mix_hex(&bg,&surface,0.5));
    m.insert("--panel".into(), with_alpha(&surface, if dark {0.55} else {0.82}));
    m.insert("--panel-solid".into(), surface.clone());
    m.insert("--panel-2".into(), mix_hex(&surface, if dark { &text } else { &bg }, if dark {0.06} else {0.34}));
    m.insert("--stroke".into(), with_alpha(&text, if dark {0.085} else {0.1}));
    m.insert("--stroke-strong".into(), with_alpha(&text, if dark {0.18} else {0.2}));
    m.insert("--text".into(), text.clone());
    m.insert("--muted".into(), muted.clone());
    m.insert("--dim".into(), dim);
    m.insert("--accent".into(), accent.clone());
    m.insert("--accent-2".into(), accent2.clone());
    m.insert("--accent-text".into(), accent_text);
    m.insert("--accent-soft".into(), with_alpha(&accent,0.13));
    m.insert("--accent-contrast".into(), if luminance(&accent)>0.45 { "#0a0b0d".into() } else { "#ffffff".into() });
    m.insert("--green".into(), to_hex(parse_hex(&p.good).0,parse_hex(&p.good).1,parse_hex(&p.good).2));
    m.insert("--amber".into(), to_hex(parse_hex(&p.warn).0,parse_hex(&p.warn).1,parse_hex(&p.warn).2));
    m.insert("--red".into(), to_hex(parse_hex(&p.bad).0,parse_hex(&p.bad).1,parse_hex(&p.bad).2));
    m.insert("--violet".into(), accent2);
    m.insert("--shadow".into(), if dark { "0 18px 50px -24px rgba(0, 0, 0, 0.85)".into() } else { "0 18px 50px -28px rgba(15, 23, 42, 0.28)".into() });
    m
}


/// A custom palette belongs to the theme it was made for: a dark palette
/// (background luminance below 0.42, the same split `applyPaletteToDom` uses)
/// is only applied in the dark theme and a light one only in the light theme.
/// In the other theme the built-in palette for that theme is used, so the
/// theme toggle always switches between a dark and a light look.
pub fn custom_active(s: &crate::settings_model::Settings) -> bool {
    if !s.appearance.custom {
        return false;
    }
    let palette_light = luminance(&s.appearance.bg) >= 0.42;
    palette_light == (s.theme == "light")
}
