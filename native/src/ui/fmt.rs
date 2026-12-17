//! Number formatting helpers from app.js / chart.js.

/// JavaScript's `Number.prototype.toFixed` for the small values used here.
pub fn to_fixed(value: f64, digits: usize) -> String {
    let factor = 10f64.powi(digits as i32);
    // toFixed rounds half away from zero on the decimal value.
    let rounded = (value * factor).round() / factor;
    format!("{rounded:.digits$}")
}

/// `String(number)` for a value that has at most a few decimals.
pub fn js_string(value: f64) -> String {
    crate::settings_model::js_num_to_string(value)
}

/// `fmtMs` from app.js.
pub fn fmt_ms(value: Option<f64>) -> String {
    let Some(v) = value.filter(|v| v.is_finite()) else { return "—".into() };
    if v >= 100.0 {
        return js_string(v.round());
    }
    if v >= 1.0 {
        return to_fixed(v, 1);
    }
    js_string((v * 100.0).round() / 100.0)
}

/// `formatValue` from chart.js (drops a trailing ".0" from 10..100).
pub fn chart_value(value: Option<f64>) -> String {
    let Some(v) = value.filter(|v| v.is_finite()) else { return "—".into() };
    if v >= 100.0 {
        return js_string(v.round());
    }
    if v >= 10.0 {
        let s = to_fixed(v, 1);
        return s.strip_suffix(".0").map(str::to_string).unwrap_or(s);
    }
    if v >= 1.0 {
        return to_fixed(v, 1);
    }
    js_string((v * 100.0).round() / 100.0)
}

pub fn fmt_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let units = ["KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut index: i32 = -1;
    loop {
        size /= 1024.0;
        index += 1;
        if !(size >= 1024.0 && (index as usize) < units.len() - 1) {
            break;
        }
    }
    format!("{} {}", to_fixed(size, if size >= 100.0 { 0 } else { 1 }), units[index as usize])
}

pub fn fmt_uptime(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    format!("{:02}:{:02}:{:02}", total / 3600, (total % 3600) / 60, total % 60)
}

pub fn fmt_interval(ms: i64) -> String {
    if ms >= 1000 {
        format!("{}s", to_fixed(ms as f64 / 1000.0, if ms % 1000 == 0 { 0 } else { 1 }))
    } else {
        format!("{ms}ms")
    }
}

pub fn window_label(seconds: i64) -> &'static str {
    match seconds {
        60 => "minute",
        300 => "5 minutes",
        900 => "15 minutes",
        _ => "hour",
    }
}

/// `Intl.NumberFormat().format(n)` with the en-US grouping.
pub fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `formatClock` from chart.js (local time).
pub fn clock(ms: i64, seconds: bool) -> String {
    use chrono::TimeZone;
    let dt = chrono::Local.timestamp_millis_opt(ms).single().unwrap_or_else(chrono::Local::now);
    if seconds { dt.format("%H:%M:%S").to_string() } else { dt.format("%H:%M").to_string() }
}

/// `qualityFor(host, ms)` -> (label, class).
pub fn quality(category: &str, ms: Option<f64>) -> (&'static str, &'static str) {
    let Some(ms) = ms else { return ("Waiting", "idle") };
    let local = category == "local";
    let (a, b, c) = if local { (10.0, 40.0, 100.0) } else { (30.0, 80.0, 150.0) };
    if ms <= a {
        ("Excellent", "excellent")
    } else if ms <= b {
        ("Good", "good")
    } else if ms <= c {
        ("Fair", "fair")
    } else {
        ("Poor", "poor")
    }
}
