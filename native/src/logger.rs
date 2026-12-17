//! Port of src/logger.js: buffered CSV / JSONL probe logging with a daily file.

use crate::settings_model::{js_num_to_string, Host, LoggingCfg};
use chrono::Local;
use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogInfo {
    pub enabled: bool,
    pub dir: String,
    pub format: String,
    pub mode: String,
    pub file: String,
    pub rows: u64,
    pub bytes: u64,
    pub buffered: usize,
    pub last_error: Option<String>,
}

struct Inner {
    cfg: LoggingCfg,
    base_dir: PathBuf,
    buffer: Vec<String>,
    rows: u64,
    bytes: u64,
    file: Option<PathBuf>,
    file_empty: bool,
    last_error: Option<String>,
}

type InfoCallback = Arc<dyn Fn(LogInfo) + Send + Sync>;

#[derive(Clone)]
pub struct ProbeLogger {
    inner: Arc<Mutex<Inner>>,
    on_info: Arc<Mutex<Option<InfoCallback>>>,
}

pub fn csv_escape(value: &str) -> String {
    if value.contains(['"', ',', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn iso_time(ms: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .unwrap_or_else(chrono::Utc::now)
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn resolve_dir_inner(g: &Inner) -> PathBuf {
    let d = g.cfg.dir.trim();
    if d.is_empty() { g.base_dir.join("logs") } else { PathBuf::from(d) }
}

fn target_file_inner(g: &Inner) -> PathBuf {
    let ext = if g.cfg.format == "jsonl" { "jsonl" } else { "csv" };
    resolve_dir_inner(g).join(format!("sir-latency-monitor-{}.{}", Local::now().format("%Y-%m-%d"), ext))
}

fn info_inner(g: &Inner) -> LogInfo {
    LogInfo {
        enabled: g.cfg.enabled,
        dir: resolve_dir_inner(g).to_string_lossy().into_owned(),
        format: g.cfg.format.clone(),
        mode: g.cfg.mode.clone(),
        file: g.file.clone().unwrap_or_else(|| target_file_inner(g)).to_string_lossy().into_owned(),
        rows: g.rows,
        bytes: g.bytes,
        buffered: g.buffer.len(),
        last_error: g.last_error.clone(),
    }
}

impl ProbeLogger {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                cfg: LoggingCfg { enabled: false, dir: String::new(), format: "csv".into(), mode: "all".into() },
                base_dir,
                buffer: vec![],
                rows: 0,
                bytes: 0,
                file: None,
                file_empty: true,
                last_error: None,
            })),
            on_info: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_on_info(&self, cb: impl Fn(LogInfo) + Send + Sync + 'static) {
        *self.on_info.lock().unwrap() = Some(Arc::new(cb));
    }

    fn emit(&self) {
        let info = self.get_info();
        let cb = self.on_info.lock().unwrap().clone();
        if let Some(cb) = cb { cb(info); }
    }

    pub fn configure(&self, cfg: &LoggingCfg) {
        let has_buffer = !self.inner.lock().unwrap().buffer.is_empty();
        if has_buffer { self.flush(); }
        {
            let mut g = self.inner.lock().unwrap();
            let next = LoggingCfg {
                enabled: cfg.enabled,
                dir: cfg.dir.clone(),
                format: if cfg.format == "jsonl" { "jsonl".into() } else { "csv".into() },
                mode: if cfg.mode == "failures" { "failures".into() } else { "all".into() },
            };
            let reset_file = next.format != g.cfg.format || next.dir != g.cfg.dir;
            g.cfg = next;
            if reset_file {
                g.file = None;
                g.file_empty = true;
            }
            if g.cfg.enabled {
                let dir = resolve_dir_inner(&g);
                match fs::create_dir_all(&dir) {
                    Ok(_) => g.last_error = None,
                    Err(e) => g.last_error = Some(e.to_string()),
                }
            }
        }
        self.emit();
    }

    pub fn resolve_dir(&self) -> PathBuf {
        resolve_dir_inner(&self.inner.lock().unwrap())
    }

    pub fn log(&self, host: &Host, ok: bool, latency: Option<f64>, error: Option<&str>, timestamp_ms: i64) {
        let should_flush = {
            let mut g = self.inner.lock().unwrap();
            if !g.cfg.enabled { return; }
            if g.cfg.mode == "failures" && ok { return; }
            let method = if host.mode == "tcp" { format!("tcp:{}", host.port) } else { "icmp".to_string() };
            let ts = iso_time(timestamp_ms);
            let line = if g.cfg.format == "jsonl" {
                let latency_json = match (ok, latency) {
                    (true, Some(v)) if v.fract() == 0.0 => serde_json::json!(v as i64),
                    (true, Some(v)) => serde_json::json!(v),
                    _ => serde_json::Value::Null,
                };
                let mut obj = serde_json::Map::new();
                obj.insert("timestamp".into(), ts.into());
                obj.insert("hostId".into(), host.id.clone().into());
                obj.insert("host".into(), host.label.clone().into());
                obj.insert("address".into(), host.address.clone().into());
                obj.insert("category".into(), host.category.clone().into());
                obj.insert("method".into(), method.into());
                obj.insert("success".into(), ok.into());
                obj.insert("latencyMs".into(), latency_json);
                obj.insert("error".into(), if ok { serde_json::Value::Null } else { error.unwrap_or("error").into() });
                serde_json::Value::Object(obj).to_string()
            } else {
                [
                    ts,
                    host.id.clone(),
                    host.label.clone(),
                    host.address.clone(),
                    host.category.clone(),
                    method,
                    if ok { "1".into() } else { "0".into() },
                    if ok { latency.map(js_num_to_string).unwrap_or_default() } else { String::new() },
                    if ok { String::new() } else { error.unwrap_or("error").to_string() },
                ]
                .iter()
                .map(|s| csv_escape(s))
                .collect::<Vec<_>>()
                .join(",")
            };
            g.buffer.push(line);
            g.buffer.len() >= 4000
        };
        if should_flush { self.flush(); }
    }

    pub fn flush(&self) {
        {
            let mut g = self.inner.lock().unwrap();
            if !g.cfg.enabled || g.buffer.is_empty() { return; }
            let lines = std::mem::take(&mut g.buffer);
            let result = (|| -> std::io::Result<String> {
                fs::create_dir_all(resolve_dir_inner(&g))?;
                let target = target_file_inner(&g);
                if g.file.as_ref() != Some(&target) {
                    g.file_empty = fs::metadata(&target).map(|m| m.len() == 0).unwrap_or(true);
                    g.file = Some(target.clone());
                }
                let new_csv = g.file_empty && g.cfg.format == "csv";
                let mut payload = String::new();
                if new_csv { payload.push_str("timestamp,host_id,host,address,category,method,success,latency_ms,error\n"); }
                payload.push_str(&lines.join("\n"));
                payload.push('\n');
                let mut f = OpenOptions::new().create(true).append(true).open(&target)?;
                if new_csv { f.write_all("\u{feff}".as_bytes())?; }
                f.write_all(payload.as_bytes())?;
                Ok(payload)
            })();
            match result {
                Ok(payload) => {
                    g.file_empty = false;
                    g.rows += lines.len() as u64;
                    g.bytes += payload.len() as u64;
                    g.last_error = None;
                }
                Err(e) => {
                    let mut restored = lines;
                    restored.append(&mut g.buffer);
                    g.buffer = restored;
                    g.last_error = Some(e.to_string());
                }
            }
        }
        self.emit();
    }

    pub fn get_info(&self) -> LogInfo {
        info_inner(&self.inner.lock().unwrap())
    }

    pub fn reset_session_counters(&self) {
        {
            let mut g = self.inner.lock().unwrap();
            g.rows = 0;
            g.bytes = 0;
        }
        self.emit();
    }
}
