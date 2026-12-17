//! Port of src/settings.js. Settings are kept as JSON (exactly like the
//! Electron app, unknown keys survive a round trip) and normalised with the
//! same rules. A typed view (`Settings`) is derived for use in Rust code.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashSet;

pub const HOST_COLORS: &[&str] = &[
    "#cbd5e1", "#94a3b8", "#fbbf24", "#34d399", "#fb7185",
    "#a78bfa", "#f472b6", "#4ade80", "#fb923c", "#e879f9",
];
pub const LEGACY_HOST_COLORS: &[&str] = &[
    "#22d3ee", "#a78bfa", "#fbbf24", "#34d399", "#fb7185",
    "#60a5fa", "#f472b6", "#4ade80", "#fb923c", "#e879f9",
];
pub const GRAPH_WINDOWS: &[f64] = &[60.0, 300.0, 900.0, 3600.0];

const APPEARANCE_KEYS: &[&str] = &["accent", "bg", "surface", "text", "muted", "good", "warn", "bad"];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    pub custom: bool,
    pub accent: String,
    pub bg: String,
    pub surface: String,
    pub text: String,
    pub muted: String,
    pub good: String,
    pub warn: String,
    pub bad: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LoggingCfg {
    pub enabled: bool,
    pub dir: String,
    pub format: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AlertsCfg {
    pub enabled: bool,
    pub latency_ms: i64,
    pub loss_streak: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct WebCfg {
    pub enabled: bool,
    pub scope: String,
    pub port: u16,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Host {
    pub id: String,
    pub label: String,
    pub address: String,
    pub category: String,
    pub mode: String,
    pub port: u16,
    pub color: String,
    pub enabled: bool,
}

/// Typed, read-only view of the normalised settings JSON.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub interval_ms: i64,
    pub smooth_graphs: bool,
    pub timeout_ms: i64,
    pub precision_mode: bool,
    pub graph_enabled: bool,
    pub graph_window_sec: i64,
    pub theme: String,
    pub appearance: Appearance,
    pub sidebar_collapsed: bool,
    pub show_tiles: bool,
    pub flat_style: bool,
    pub always_on_top: bool,
    pub launch_at_login: bool,
    pub start_minimized: bool,
    pub minimize_to_tray: bool,
    pub auto_check_for_updates: bool,
    pub logging: LoggingCfg,
    pub alerts: AlertsCfg,
    pub web: WebCfg,
    pub hosts: Vec<Host>,
}

impl Settings {
    pub fn from_value(v: &Value) -> Settings {
        serde_json::from_value(v.clone()).unwrap_or_default()
    }
}

pub fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn random_token() -> String {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect::<String>()
}

/* ---------------------------- JS semantics ---------------------------- */

/// `!!value`
pub fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `value !== false`
fn not_false(v: Option<&Value>) -> bool {
    !matches!(v, Some(Value::Bool(false)))
}

/// `Number(value)`
fn js_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => if *b { 1.0 } else { 0.0 },
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(Value::Array(a)) if a.is_empty() => 0.0,
        Some(_) => f64::NAN,
    }
}

/// `String(value || '')`
fn js_string_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(true)) => "true".into(),
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            if f == 0.0 { String::new() } else { js_num_to_string(f) }
        }
        Some(_) => String::new(),
    }
}

pub fn js_num_to_string(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", f as i64) } else { format!("{}", f) }
}

fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn clamp_int(v: Option<&Value>, min: i64, max: i64, fallback: i64) -> i64 {
    let n = js_number(v);
    if !n.is_finite() { return fallback; }
    let r = js_round(n);
    r.max(min as f64).min(max as f64) as i64
}

fn is_hex6(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

pub fn normalize_color(value: Option<&Value>, fallback: &str) -> String {
    let mut color = js_string_or_empty(value).trim().to_string();
    if color.len() == 4 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        let c: Vec<char> = color.chars().collect();
        color = format!("#{}{}{}{}{}{}", c[1], c[1], c[2], c[2], c[3], c[3]);
    }
    if is_hex6(&color) { color.to_lowercase() } else { fallback.to_string() }
}

/* ------------------------------ defaults ------------------------------ */

fn default_appearance() -> Value {
    json!({
        "custom": false,
        "accent": "#94a3b8",
        "bg": "#0a0b0d",
        "surface": "#14161a",
        "text": "#e8eaed",
        "muted": "#9aa1ab",
        "good": "#34d399",
        "warn": "#fbbf24",
        "bad": "#fb7185"
    })
}

pub fn base_settings() -> Value {
    json!({
        "version": 4,
        "intervalMs": 1000,
        "smoothGraphs": false,
        "timeoutMs": 2000,
        "precisionMode": true,
        "graphEnabled": true,
        "graphWindowSec": 300,
        "theme": "dark",
        "appearance": default_appearance(),
        "sidebarCollapsed": false,
        "showTiles": true,
        "flatStyle": false,
        "alwaysOnTop": false,
        "launchAtLogin": false,
        "startMinimized": false,
        "minimizeToTray": false,
        "autoCheckForUpdates": true,
        "logging": { "enabled": false, "dir": "", "format": "csv", "mode": "all" },
        "alerts": { "enabled": false, "latencyMs": 120, "lossStreak": 2 },
        "web": { "enabled": false, "scope": "lan", "port": 8675, "token": "" }
    })
}

pub fn create_default_hosts(gateway: Option<&str>) -> Value {
    let gw = gateway.filter(|s| !s.is_empty()).unwrap_or("192.168.1.1");
    json!([
        { "id": uid(), "label": "Gateway", "address": gw, "category": "local", "mode": "icmp", "port": 443, "color": HOST_COLORS[0], "enabled": true },
        { "id": uid(), "label": "Loopback", "address": "127.0.0.1", "category": "local", "mode": "icmp", "port": 443, "color": HOST_COLORS[1], "enabled": true },
        { "id": uid(), "label": "Cloudflare DNS", "address": "1.1.1.1", "category": "wan", "mode": "icmp", "port": 443, "color": HOST_COLORS[2], "enabled": true },
        { "id": uid(), "label": "Google DNS", "address": "8.8.8.8", "category": "wan", "mode": "icmp", "port": 443, "color": HOST_COLORS[3], "enabled": true },
        { "id": uid(), "label": "Quad9 DNS", "address": "9.9.9.9", "category": "wan", "mode": "icmp", "port": 443, "color": HOST_COLORS[4], "enabled": true }
    ])
}

/* ------------------------------- merging ------------------------------- */

/// `mergeSettings(base, patch)`: objects merge recursively, everything else
/// (arrays included) is replaced.
pub fn merge_settings(base: &Value, patch: &Value) -> Value {
    let mut out = match base {
        Value::Object(_) | Value::Array(_) => base.clone(),
        _ => Value::Object(Map::new()),
    };
    let Value::Object(p) = patch else { return out; };
    let Value::Object(o) = &mut out else { return out; };
    for (key, value) in p {
        if key == "__proto__" || key == "constructor" || key == "prototype" { continue; }
        let merged = match (value, o.get(key)) {
            (Value::Object(_), Some(existing @ Value::Object(_))) => merge_settings(existing, value),
            _ => value.clone(),
        };
        o.insert(key.clone(), merged);
    }
    out
}

/* ----------------------------- normalising ----------------------------- */

pub fn normalize_host(raw: &Value) -> Option<Value> {
    let obj = raw.as_object()?;
    let address = js_string_or_empty(obj.get("address")).trim().to_string();
    if address.is_empty() || address.encode_utf16().count() > 253 || address.chars().any(char::is_whitespace) {
        return None;
    }
    let color = match obj.get("color") {
        Some(Value::String(c)) if is_hex6(c) => c.clone(),
        _ => HOST_COLORS[0].to_string(),
    };
    let label_trimmed = js_string_or_empty(obj.get("label")).trim().to_string();
    let label: String = label_trimmed.chars().take(60).collect();
    let label = if label.is_empty() { address.clone() } else { label };
    let id = match obj.get("id") {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => uid(),
    };
    let category = if obj.get("category").and_then(Value::as_str) == Some("wan") { "wan" } else { "local" };
    let mode = if obj.get("mode").and_then(Value::as_str) == Some("tcp") { "tcp" } else { "icmp" };
    Some(json!({
        "id": id,
        "label": label,
        "address": address,
        "category": category,
        "mode": mode,
        "port": clamp_int(obj.get("port"), 1, 65535, 443),
        "color": color,
        "enabled": not_false(obj.get("enabled"))
    }))
}

pub fn normalize_settings(raw: &Value) -> Value {
    let mut s = merge_settings(&base_settings(), raw);
    let raw_obj = raw.as_object();
    let file_version = {
        let n = js_number(s.get("version"));
        if n.is_finite() && n != 0.0 { n } else { 1.0 }
    };

    let smooth = match raw_obj {
        Some(r) if r.contains_key("smoothGraphs") => truthy(r.get("smoothGraphs")),
        Some(r) => matches!(r.get("intervalMs"), Some(Value::String(v)) if v == "smooth")
            || r.get("intervalMs").and_then(Value::as_f64) == Some(0.0),
        None => false,
    };

    let o = s.as_object_mut().expect("settings object");
    o.insert("smoothGraphs".into(), json!(smooth));
    let interval = if smooth { 1000 } else { clamp_int(o.get("intervalMs"), 250, 60000, 1000) };
    o.insert("intervalMs".into(), json!(interval));
    o.insert("timeoutMs".into(), json!(clamp_int(o.get("timeoutMs"), 500, 30000, 2000)));
    o.insert("precisionMode".into(), json!(not_false(o.get("precisionMode"))));
    o.insert("graphEnabled".into(), json!(not_false(o.get("graphEnabled"))));
    let gw = js_number(o.get("graphWindowSec"));
    o.insert("graphWindowSec".into(), json!(if GRAPH_WINDOWS.contains(&gw) { gw as i64 } else { 300 }));
    let theme = if o.get("theme").and_then(Value::as_str) == Some("light") { "light" } else { "dark" };
    o.insert("theme".into(), json!(theme));
    o.insert("sidebarCollapsed".into(), json!(truthy(o.get("sidebarCollapsed"))));
    o.insert("showTiles".into(), json!(not_false(o.get("showTiles"))));
    o.insert("flatStyle".into(), json!(truthy(o.get("flatStyle"))));
    o.insert("alwaysOnTop".into(), json!(truthy(o.get("alwaysOnTop"))));
    o.insert("launchAtLogin".into(), json!(truthy(o.get("launchAtLogin"))));
    o.insert("startMinimized".into(), json!(truthy(o.get("startMinimized"))));
    o.insert("minimizeToTray".into(), json!(truthy(o.get("minimizeToTray"))));
    o.insert("autoCheckForUpdates".into(), json!(not_false(o.get("autoCheckForUpdates"))));

    // appearance
    let base_app = default_appearance();
    let current = o.get("appearance").cloned().unwrap_or(Value::Null);
    let mut appearance = merge_settings(&base_app, if current.is_object() { &current } else { &Value::Null });
    {
        let a = appearance.as_object_mut().unwrap();
        a.insert("custom".into(), json!(truthy(a.get("custom"))));
        for key in APPEARANCE_KEYS {
            let fallback = base_app[*key].as_str().unwrap().to_string();
            let c = normalize_color(a.get(*key), &fallback);
            a.insert((*key).into(), json!(c));
        }
    }
    o.insert("appearance".into(), appearance);

    // logging
    let base = base_settings();
    let current = o.get("logging").cloned().unwrap_or(Value::Null);
    let mut logging = merge_settings(&base["logging"], if current.is_object() { &current } else { &Value::Null });
    {
        let l = logging.as_object_mut().unwrap();
        l.insert("enabled".into(), json!(truthy(l.get("enabled"))));
        let dir = l.get("dir").and_then(Value::as_str).unwrap_or("").to_string();
        l.insert("dir".into(), json!(dir));
        let format = if l.get("format").and_then(Value::as_str) == Some("jsonl") { "jsonl" } else { "csv" };
        l.insert("format".into(), json!(format));
        let mode = if l.get("mode").and_then(Value::as_str) == Some("failures") { "failures" } else { "all" };
        l.insert("mode".into(), json!(mode));
    }
    o.insert("logging".into(), logging);

    // alerts
    let current = o.get("alerts").cloned().unwrap_or(Value::Null);
    let mut alerts = merge_settings(&base["alerts"], if current.is_object() { &current } else { &Value::Null });
    {
        let a = alerts.as_object_mut().unwrap();
        a.insert("enabled".into(), json!(truthy(a.get("enabled"))));
        a.insert("latencyMs".into(), json!(clamp_int(a.get("latencyMs"), 10, 10000, 120)));
        a.insert("lossStreak".into(), json!(clamp_int(a.get("lossStreak"), 1, 20, 2)));
    }
    o.insert("alerts".into(), alerts);

    // web
    let current = o.get("web").cloned().unwrap_or(Value::Null);
    let mut web = merge_settings(&base["web"], if current.is_object() { &current } else { &Value::Null });
    {
        let w = web.as_object_mut().unwrap();
        w.insert("enabled".into(), json!(truthy(w.get("enabled"))));
        let scope = if w.get("scope").and_then(Value::as_str) == Some("wan") { "wan" } else { "lan" };
        w.insert("scope".into(), json!(scope));
        w.insert("port".into(), json!(clamp_int(w.get("port"), 1024, 65535, 8675)));
        let token = js_string_or_empty(w.get("token")).trim().to_string();
        let valid = (16..=64).contains(&token.len()) && token.chars().all(|c| c.is_ascii_hexdigit());
        w.insert("token".into(), json!(if valid { token.to_lowercase() } else { random_token() }));
    }
    o.insert("web".into(), web);

    // hosts
    let mut hosts: Vec<Value> = match o.get("hosts") {
        Some(Value::Array(arr)) => arr.iter().filter_map(normalize_host).collect(),
        _ => vec![],
    };
    let mut seen = HashSet::new();
    for host in hosts.iter_mut() {
        let mut id = host["id"].as_str().unwrap_or_default().to_string();
        if seen.contains(&id) {
            id = uid();
            host["id"] = json!(id.clone());
        }
        seen.insert(id);
        if file_version < 2.0 {
            let color = host["color"].as_str().unwrap_or_default().to_lowercase();
            if let Some(idx) = LEGACY_HOST_COLORS.iter().position(|c| *c == color) {
                host["color"] = json!(HOST_COLORS[idx]);
            }
        }
    }
    o.insert("hosts".into(), Value::Array(hosts));
    o.insert("version".into(), json!(3));
    s
}

pub fn pick_host_color(hosts: &[Host], requested: Option<&Value>) -> String {
    if let Some(Value::String(r)) = requested {
        if is_hex6(r) { return r.clone(); }
    }
    let used: HashSet<String> = hosts.iter().map(|h| h.color.to_lowercase()).collect();
    HOST_COLORS
        .iter()
        .find(|c| !used.contains(&c.to_lowercase()))
        .map(|c| c.to_string())
        .unwrap_or_else(|| HOST_COLORS[hosts.len() % HOST_COLORS.len()].to_string())
}

/* ------------------------------ file I/O ------------------------------- */

pub struct Loaded {
    pub settings: Value,
    pub first_run: bool,
    pub migrated: bool,
}

pub fn load_settings(file: &std::path::Path, gateway: Option<&str>) -> Loaded {
    let mut first_run = false;
    let mut raw: Option<Value> = match std::fs::read_to_string(file) {
        Ok(text) => match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
            Ok(v) => Some(v),
            Err(_) => { first_run = true; None }
        },
        Err(_) => { first_run = true; None }
    };
    if !matches!(raw, Some(Value::Object(_))) {
        first_run = true;
        let mut base = base_settings();
        base["hosts"] = create_default_hosts(gateway);
        raw = Some(base);
    }
    let raw = raw.unwrap();
    let settings = normalize_settings(&raw);
    let v = js_number(raw.get("version"));
    let migrated = v < 3.0; // NaN < 3 is false, as in JS
    Loaded { settings, first_run, migrated }
}

pub fn save_settings(file: &std::path::Path, settings: &Value) -> std::io::Result<()> {
    if let Some(dir) = file.parent() { std::fs::create_dir_all(dir)?; }
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, serde_json::to_string_pretty(settings).unwrap_or_default())?;
    std::fs::rename(&tmp, file)
}
