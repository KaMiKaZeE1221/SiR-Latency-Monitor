//! The SiR Latency Monitor backend: a port of the Electron main process (main.js) without
//! any UI toolkit. The egui front end reads this state directly every frame
//! and calls the methods below where the Electron renderer used IPC.

use crate::logger::{LogInfo, ProbeLogger};
use crate::model::{self, HistoryPoint, Stats};
use crate::settings_model::{self, merge_settings, normalize_host, normalize_settings, pick_host_color, Host, Settings};
use crate::systeminfo::{self, GatewayInfo};
use crate::{palette, platform, web, web_history};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub const HISTORY_SPAN_MS: i64 = 3700 * 1000;
pub const HISTORY_MAX_POINTS: usize = 7400;

pub type Repaint = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warn,
    Danger,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub title: String,
    pub message: String,
    pub tone: Tone,
}

#[derive(Default)]
struct Runner {
    generation: u64,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

pub struct Core {
    pub version: String,
    pub rt: tokio::runtime::Handle,
    settings: Mutex<Value>,
    typed: Mutex<Settings>,
    settings_file: PathBuf,
    pub data_dir: PathBuf,
    pub gateway: Mutex<Option<GatewayInfo>>,
    pub history: Mutex<HashMap<String, VecDeque<HistoryPoint>>>,
    pub stats: Mutex<HashMap<String, Stats>>,
    pub session_start: Mutex<i64>,
    paused: AtomicBool,
    logger: ProbeLogger,
    web: OnceLock<web::WebServer>,
    web_info: Mutex<Value>,
    log_info: Mutex<Option<LogInfo>>,
    runner: Mutex<Runner>,
    repaint: Mutex<Option<Repaint>>,
    toasts: Mutex<Vec<Toast>>,
    alert_throttle: Mutex<HashMap<String, i64>>,
    /// True while the app window is in the foreground (alerts stay in-app then).
    pub focused: AtomicBool,
    /// Bumped whenever a probe result arrives, so the UI knows it has new data.
    pub data_rev: AtomicU64,
    /// Bumped whenever settings change.
    pub settings_rev: AtomicU64,
    /// Set by the tray "Pause" item etc. so the UI can react.
    pub on_settings_applied: Mutex<Option<Arc<dyn Fn(&Settings) + Send + Sync>>>,
}

pub type Shared = Arc<Core>;

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn hostname() -> String {
    gethostname::gethostname().to_string_lossy().into_owned()
}

fn web_appearance(settings: &Settings) -> Value {
    let theme = if settings.theme == "light" { "light" } else { "dark" };
    json!({
        "theme": theme,
        "custom": palette::custom_active(settings),
        "vars": if palette::custom_active(settings) { serde_json::to_value(palette::palette_vars(&settings.appearance)).unwrap_or(Value::Null) } else { Value::Null }
    })
}

pub const APP_NAME: &str = "SiR Latency Monitor";
/// Data folder name before the rename (NetPulse 1.3.x and the Electron app).
const LEGACY_DATA_FOLDER: &str = "NetPulse";

/// Test runs point the data folder elsewhere with SIR_LATENCY_USER_DATA
/// (or the older NETPULSE_USER_DATA).
fn data_override() -> Option<PathBuf> {
    ["SIR_LATENCY_USER_DATA", "NETPULSE_USER_DATA"]
        .iter()
        .find_map(|name| std::env::var_os(name).filter(|v| !v.is_empty()))
        .map(PathBuf::from)
}

fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_default())
}

/// %APPDATA%\SiR Latency Monitor: settings, window state and default logs.
pub fn user_data_dir() -> PathBuf {
    data_override().unwrap_or_else(|| appdata().join(APP_NAME))
}

pub fn isolated() -> bool {
    data_override().is_some()
}

/// First launch after the rename: copy %APPDATA%\NetPulse into the new data
/// folder so settings, targets and logs carry over. The old folder is kept.
pub fn migrate_legacy_data() {
    if isolated() {
        return;
    }
    let _ = migrate_data_folder(&appdata().join(LEGACY_DATA_FOLDER), &user_data_dir());
}

/// Copies `old` into `new` when `new` has no settings yet and `old` does.
/// Returns true when something was copied.
pub fn migrate_data_folder(old: &Path, new: &Path) -> bool {
    if new.join("settings.json").exists() || !old.join("settings.json").is_file() {
        return false;
    }
    fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let target = to.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                copy_tree(&entry.path(), &target)?;
            } else if kind.is_file() && !target.exists() {
                std::fs::copy(entry.path(), &target)?;
            }
        }
        Ok(())
    }
    copy_tree(old, new).is_ok()
}

#[cfg(test)]
mod migrate_tests {
    use super::migrate_data_folder;

    #[test]
    fn copies_old_data_once() {
        let root = std::env::temp_dir().join(format!("sir-latency-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join("NetPulse"), root.join("SiR Latency Monitor"));
        std::fs::create_dir_all(old.join("logs")).unwrap();
        std::fs::write(old.join("settings.json"), "{\"theme\":\"light\"}").unwrap();
        std::fs::write(old.join("window-state.json"), "{}").unwrap();
        std::fs::write(old.join("logs").join("a.csv"), "x").unwrap();
        assert!(migrate_data_folder(&old, &new));
        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "{\"theme\":\"light\"}");
        assert!(new.join("window-state.json").exists() && new.join("logs").join("a.csv").exists());
        assert!(old.join("settings.json").exists(), "the old folder is kept");
        // Once the new folder has settings it is never overwritten.
        std::fs::write(new.join("settings.json"), "{\"theme\":\"dark\"}").unwrap();
        assert!(!migrate_data_folder(&old, &new));
        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "{\"theme\":\"dark\"}");
        // Nothing to migrate from.
        assert!(!migrate_data_folder(&root.join("missing"), &root.join("other")));
        let _ = std::fs::remove_dir_all(&root);
    }
}

impl Core {
    pub fn start(rt: tokio::runtime::Handle) -> Shared {
        let data_dir = user_data_dir();
        let _ = std::fs::create_dir_all(&data_dir);
        let settings_file = data_dir.join("settings.json");

        // A first run needs the gateway for the default targets; otherwise the
        // window opens straight away and the network is detected in the background.
        let first_run = !settings_file.is_file();
        let gateway = if first_run { Some(rt.block_on(systeminfo::detect_network())) } else { None };
        let loaded = settings_model::load_settings(&settings_file, gateway.as_ref().and_then(|g| g.gateway.as_deref()));
        if loaded.first_run || loaded.migrated {
            let _ = settings_model::save_settings(&settings_file, &loaded.settings);
        }

        let core: Shared = Arc::new(Core {
            version: env!("CARGO_PKG_VERSION").to_string(),
            rt: rt.clone(),
            typed: Mutex::new(Settings::from_value(&loaded.settings)),
            settings: Mutex::new(loaded.settings),
            settings_file,
            data_dir: data_dir.clone(),
            gateway: Mutex::new(gateway),
            history: Mutex::new(HashMap::new()),
            stats: Mutex::new(HashMap::new()),
            session_start: Mutex::new(now_ms()),
            paused: AtomicBool::new(false),
            logger: ProbeLogger::new(data_dir),
            web: OnceLock::new(),
            web_info: Mutex::new(json!({})),
            log_info: Mutex::new(None),
            runner: Mutex::new(Runner::default()),
            repaint: Mutex::new(None),
            toasts: Mutex::new(vec![]),
            alert_throttle: Mutex::new(HashMap::new()),
            focused: AtomicBool::new(true),
            data_rev: AtomicU64::new(0),
            settings_rev: AtomicU64::new(0),
            on_settings_applied: Mutex::new(None),
        });

        let typed = core.settings();
        core.logger.configure(&typed.logging);
        {
            let weak = Arc::downgrade(&core);
            core.logger.set_on_info(move |info| {
                if let Some(core) = weak.upgrade() {
                    *core.log_info.lock() = Some(info);
                    core.repaint();
                }
            });
        }
        *core.log_info.lock() = Some(core.logger.get_info());
        {
            let logger = core.logger.clone();
            rt.spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                    logger.flush();
                }
            });
        }

        web::set_runtime(rt.clone());
        let weak = Arc::downgrade(&core);
        let server = web::WebServer::new(Arc::new(move || match weak.upgrade() {
            Some(core) => core.build_web_snapshot(),
            None => json!({}),
        }));
        {
            let weak = Arc::downgrade(&core);
            server.set_on_info(move |info| {
                if let Some(core) = weak.upgrade() {
                    core.apply_web_info(info);
                    core.repaint();
                }
            });
        }
        let _ = core.web.set(server);
        let info = core.web().configure(&typed.web);
        core.apply_web_info(info);

        core.configure_runner();

        if core.gateway.lock().is_none() {
            let c = core.clone();
            rt.spawn(async move {
                c.refresh_gateway().await;
            });
        }
        core
    }

    pub fn set_repaint(&self, repaint: Repaint) {
        *self.repaint.lock() = Some(repaint);
    }

    pub fn repaint(&self) {
        let cb = self.repaint.lock().clone();
        if let Some(cb) = cb {
            cb();
        }
    }

    pub fn settings(&self) -> Settings {
        self.typed.lock().clone()
    }

    pub fn settings_value(&self) -> Value {
        self.settings.lock().clone()
    }

    pub fn paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    fn web(&self) -> &web::WebServer {
        self.web.get().expect("web server initialised")
    }

    pub fn web_info(&self) -> Value {
        self.web_info.lock().clone()
    }

    /// `applyWebInfo`: a stale revision never overwrites a newer one.
    fn apply_web_info(&self, info: Value) {
        let mut current = self.web_info.lock();
        let cur_rev = current.get("revision").and_then(Value::as_f64);
        let new_rev = info.get("revision").and_then(Value::as_f64);
        if let (Some(c), Some(n)) = (cur_rev, new_rev) {
            if n < c {
                return;
            }
        }
        *current = info;
    }

    pub fn log_info(&self) -> Option<LogInfo> {
        self.log_info.lock().clone()
    }

    pub fn take_toasts(&self) -> Vec<Toast> {
        std::mem::take(&mut *self.toasts.lock())
    }

    pub fn toast(&self, title: impl Into<String>, message: impl Into<String>, tone: Tone) {
        self.toasts.lock().push(Toast { title: title.into(), message: message.into(), tone });
        self.repaint();
    }

    /* ----------------------------- snapshots ----------------------------- */

    fn build_web_snapshot(&self) -> Value {
        let settings = self.settings();
        let stats = self.stats.lock().clone();
        let paused = self.paused();
        let (mut wan_sum, mut wan_count, mut jitter_sum, mut jitter_count) = (0.0f64, 0u64, 0.0f64, 0u64);
        let (mut online, mut total, mut probes, mut lost) = (0u64, 0u64, 0u64, 0u64);
        let mut hosts = vec![];
        let web_window_sec = settings.graph_window_sec.max(3600);
        for host in &settings.hosts {
            let st = stats.get(&host.id);
            let enabled = host.enabled;
            let last = st.filter(|s| s.last_ok).and_then(|s| s.last);
            let avg = st.and_then(model::host_average);
            let jitter = st.and_then(model::host_jitter);
            let loss = st.map(model::host_loss).unwrap_or(0.0);
            if enabled {
                total += 1;
                if let Some(s) = st {
                    probes += s.sent;
                    lost += s.lost;
                    if s.last_ok {
                        online += 1;
                    }
                }
                if host.category == "wan" {
                    if let Some(l) = last {
                        wan_sum += l;
                        wan_count += 1;
                    }
                    if let Some(j) = jitter {
                        jitter_sum += j;
                        jitter_count += 1;
                    }
                }
            }
            let points: Vec<HistoryPoint> = self.history.lock().get(&host.id).map(|d| d.iter().copied().collect()).unwrap_or_default();
            let recent = web_history::series_for_window(&points, web_window_sec, settings.interval_ms, web_history::MAX_CHART_POINTS);
            hosts.push(json!({
                "id": host.id, "label": host.label, "address": host.address, "category": host.category,
                "mode": host.mode, "port": host.port, "color": host.color, "enabled": enabled,
                "last": last, "avg": avg, "jitter": jitter, "loss": loss,
                "sent": st.map(|s| s.sent).unwrap_or(0), "lostCount": st.map(|s| s.lost).unwrap_or(0),
                "lastOk": st.map(|s| s.last_ok).unwrap_or(false),
                "quality": model::quality(&host.category, last),
                "recent": recent
            }));
        }
        json!({
            "app": APP_NAME,
            "version": self.version,
            "updatedAt": now_ms(),
            "sessionStart": *self.session_start.lock(),
            "paused": paused,
            "intervalMs": settings.interval_ms,
            "timeoutMs": settings.timeout_ms,
            "precisionMode": settings.precision_mode,
            "graphWindowSec": settings.graph_window_sec,
            "smoothGraphs": settings.smooth_graphs,
            "flatStyle": settings.flat_style,
            "appearance": web_appearance(&settings),
            "system": { "hostname": hostname(), "platform": "win32" },
            "summary": {
                "wanLatency": if wan_count > 0 { Some(wan_sum / wan_count as f64) } else { None },
                "jitter": if jitter_count > 0 { Some(jitter_sum / jitter_count as f64) } else { None },
                "loss": if probes > 0 { (lost as f64 / probes as f64) * 100.0 } else { 0.0 },
                "online": online, "total": total, "probes": probes, "lostCount": lost
            },
            "hosts": hosts
        })
    }

    /* ------------------------------ probing ------------------------------ */

    fn configure_runner(self: &Arc<Self>) {
        let settings = self.settings();
        let paused = self.paused();
        let mut runner = self.runner.lock();
        runner.generation += 1;
        for task in runner.tasks.drain(..) {
            task.abort();
        }
        if paused {
            return;
        }
        let generation = runner.generation;
        let interval_ms = settings.interval_ms.max(250) as u64;
        let timeout_ms = settings.timeout_ms.max(250) as u64;
        let tcp_samples: u8 = if settings.precision_mode { 3 } else { 1 };
        let active: Vec<Host> = settings.hosts.into_iter().filter(|h| h.enabled).collect();
        for (index, host) in active.into_iter().enumerate() {
            let core = self.clone();
            let delay = 80 + index as u64 * 70;
            runner.tasks.push(self.rt.spawn(async move {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                core.probe_loop(host, generation, interval_ms, timeout_ms, tcp_samples).await;
            }));
        }
    }

    fn runner_current(&self, generation: u64) -> bool {
        self.runner.lock().generation == generation && !self.paused()
    }

    async fn probe_loop(self: Arc<Self>, host: Host, generation: u64, interval_ms: u64, timeout_ms: u64, tcp_samples: u8) {
        loop {
            if !self.runner_current(generation) {
                return;
            }
            let started = std::time::Instant::now();
            let samples = tcp_samples;
            let result = crate::probe::probe_host(&host.mode, &host.address, host.port, timeout_ms, samples).await;
            if !self.runner_current(generation) {
                return;
            }
            self.handle_probe_result(&host, result);
            if !self.runner_current(generation) {
                return;
            }
            let elapsed = started.elapsed().as_millis() as u64;
            let wait = interval_ms.saturating_sub(elapsed).max(100);
            tokio::time::sleep(Duration::from_millis(wait)).await;
        }
    }

    fn handle_probe_result(&self, host: &Host, result: crate::probe::ProbeOutcome) {
        let live = self.typed.lock().hosts.iter().any(|h| h.id == host.id && h.enabled);
        if !live {
            return;
        }
        let latency = if result.ok {
            result.latency.filter(|v| v.is_finite() && *v >= 0.0).map(|v| (v * 1000.0 + 0.5).floor() / 1000.0)
        } else {
            None
        };
        let ok = result.ok;
        let t = now_ms();

        let stats = {
            let mut map = self.stats.lock();
            let st = map.entry(host.id.clone()).or_default();
            st.sent += 1;
            st.last_t = t;
            if ok {
                st.success += 1;
                st.last_ok = true;
                st.loss_streak = 0;
                if let Some(lat) = latency {
                    st.last = Some(lat);
                    st.sum += lat;
                    st.min = Some(st.min.map_or(lat, |m| m.min(lat)));
                    st.max = Some(st.max.map_or(lat, |m| m.max(lat)));
                    if let Some(prev) = st.prev_latency {
                        st.jitter_sum += (lat - prev).abs();
                        st.jitter_count += 1;
                    }
                    st.prev_latency = Some(lat);
                }
            } else {
                st.lost += 1;
                st.last_ok = false;
                st.loss_streak += 1;
                st.max_loss_streak = st.max_loss_streak.max(st.loss_streak);
            }
            st.clone()
        };

        {
            let mut history = self.history.lock();
            let points = history.entry(host.id.clone()).or_default();
            points.push_back((t, latency, if ok { 1 } else { 0 }));
            while points.len() > HISTORY_MAX_POINTS {
                points.pop_front();
            }
            while points.front().map(|p| p.0 < t - HISTORY_SPAN_MS).unwrap_or(false) {
                points.pop_front();
            }
        }

        self.logger.log(host, ok, latency, result.error.as_deref(), t);
        self.maybe_alert(host, ok, latency, &stats);
        self.data_rev.fetch_add(1, Ordering::SeqCst);
        self.repaint();
    }

    /// `maybeAlert` from the renderer: an in-app toast, plus a Windows
    /// notification when the app is not the foreground window.
    fn maybe_alert(&self, host: &Host, ok: bool, latency: Option<f64>, stats: &Stats) {
        let settings = self.settings();
        if !settings.alerts.enabled || !host.enabled {
            return;
        }
        let now = now_ms();
        let mut throttle = self.alert_throttle.lock();
        let (title, message, tone) = if !ok {
            let target = settings.alerts.loss_streak.max(1) as u64;
            let key = format!("{}:loss", host.id);
            if stats.loss_streak != target || now - throttle.get(&key).copied().unwrap_or(0) <= 30000 {
                return;
            }
            throttle.insert(key, now);
            (
                format!("{} is not responding", host.label),
                format!("{} consecutive probes lost · {}", target, host.address),
                Tone::Danger,
            )
        } else if let Some(lat) = latency.filter(|l| *l >= settings.alerts.latency_ms as f64) {
            let key = format!("{}:latency", host.id);
            if now - throttle.get(&key).copied().unwrap_or(0) <= 30000 {
                return;
            }
            throttle.insert(key, now);
            (
                format!("{} latency is high", host.label),
                format!("{} ms · threshold {} ms", crate::ui::fmt::fmt_ms(Some(lat)), settings.alerts.latency_ms),
                Tone::Warn,
            )
        } else {
            return;
        };
        drop(throttle);
        if !self.focused.load(Ordering::SeqCst) {
            platform::notify(&title, &message);
        }
        self.toast(title, message, tone);
    }

    /* ------------------------------ settings ----------------------------- */

    fn set_settings(&self, value: Value) {
        *self.typed.lock() = Settings::from_value(&value);
        *self.settings.lock() = value;
    }

    /// `settings:update`. Returns an error string like the IPC handler would throw.
    pub fn commit_settings(self: &Arc<Self>, patch: &Value) {
        let touches_monitoring = ["hosts", "intervalMs", "timeoutMs", "precisionMode"].iter().any(|k| patch.get(*k).is_some());
        let next = {
            let current = self.settings.lock().clone();
            normalize_settings(&merge_settings(&current, patch))
        };
        self.set_settings(next.clone());
        let _ = settings_model::save_settings(&self.settings_file, &next);
        let typed = self.settings();
        self.logger.configure(&typed.logging);
        *self.log_info.lock() = Some(self.logger.get_info());
        if touches_monitoring {
            self.configure_runner();
        }
        let info = self.web().configure(&typed.web);
        self.apply_web_info(info);
        self.settings_rev.fetch_add(1, Ordering::SeqCst);
        let cb = self.on_settings_applied.lock().clone();
        if let Some(cb) = cb {
            cb(&typed);
        }
        self.repaint();
    }

    pub fn add_host(self: &Arc<Self>, input: Value) -> Result<(), String> {
        let mut obj = input.as_object().cloned().unwrap_or_default();
        let hosts_typed = self.settings().hosts;
        obj.insert("id".into(), json!(settings_model::uid()));
        let color = pick_host_color(&hosts_typed, obj.get("color"));
        obj.insert("color".into(), json!(color));
        let host = normalize_host(&Value::Object(obj)).ok_or("Please enter a valid address without spaces.")?;
        let mut hosts = self.settings.lock().get("hosts").and_then(Value::as_array).cloned().unwrap_or_default();
        hosts.push(host);
        self.commit_settings(&json!({ "hosts": hosts }));
        Ok(())
    }

    pub fn update_host(self: &Arc<Self>, id: &str, patch: Value) -> Result<(), String> {
        let current = self.settings.lock().get("hosts").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut hosts = Vec::with_capacity(current.len());
        for host in current {
            if host.get("id").and_then(Value::as_str) != Some(id) {
                hosts.push(host);
                continue;
            }
            let mut merged = host.as_object().cloned().unwrap_or_default();
            if let Some(p) = patch.as_object() {
                for (k, v) in p {
                    merged.insert(k.clone(), v.clone());
                }
            }
            merged.insert("id".into(), json!(id));
            hosts.push(normalize_host(&Value::Object(merged)).ok_or("Please enter a valid address without spaces.")?);
        }
        self.commit_settings(&json!({ "hosts": hosts }));
        Ok(())
    }

    /// Moves a target to position `to` (the order of cards, legend and table).
    pub fn move_host(self: &Arc<Self>, id: &str, to: usize) {
        let mut hosts = self.settings.lock().get("hosts").and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(from) = hosts.iter().position(|h| h.get("id").and_then(Value::as_str) == Some(id)) else {
            return;
        };
        let to = to.min(hosts.len() - 1);
        if from == to {
            return;
        }
        let host = hosts.remove(from);
        hosts.insert(to, host);
        self.commit_settings(&json!({ "hosts": hosts }));
    }

    pub fn remove_host(self: &Arc<Self>, id: &str) {
        self.history.lock().remove(id);
        self.stats.lock().remove(id);
        let hosts: Vec<Value> = self
            .settings
            .lock()
            .get("hosts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|h| h.get("id").and_then(Value::as_str) != Some(id))
            .collect();
        self.commit_settings(&json!({ "hosts": hosts }));
    }

    pub fn set_paused(self: &Arc<Self>, next: bool) {
        self.paused.store(next, Ordering::SeqCst);
        self.configure_runner();
        self.settings_rev.fetch_add(1, Ordering::SeqCst);
        self.repaint();
    }

    pub fn toggle_pause(self: &Arc<Self>) {
        let next = !self.paused();
        self.set_paused(next);
    }

    pub fn reset_session(&self) {
        self.history.lock().clear();
        self.stats.lock().clear();
        *self.session_start.lock() = now_ms();
        self.logger.reset_session_counters();
        *self.log_info.lock() = Some(self.logger.get_info());
        self.data_rev.fetch_add(1, Ordering::SeqCst);
    }

    pub async fn refresh_gateway(&self) -> GatewayInfo {
        let info = systeminfo::detect_network().await;
        *self.gateway.lock() = Some(info.clone());
        self.repaint();
        info
    }

    pub fn log_dir(&self) -> PathBuf {
        self.logger.resolve_dir()
    }

    pub fn open_log_dir(&self) -> Result<(), String> {
        let dir = self.logger.resolve_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        open::that_detached(&dir).map_err(|e| e.to_string())
    }

    /// `logs:export-session` CSV content and row count.
    pub fn export_session_csv(&self) -> (String, usize) {
        let settings = self.settings();
        let mut rows: Vec<(HistoryPoint, &Host)> = vec![];
        {
            let history = self.history.lock();
            for host in &settings.hosts {
                if let Some(points) = history.get(&host.id) {
                    for p in points {
                        rows.push((*p, host));
                    }
                }
            }
        }
        rows.sort_by_key(|r| r.0 .0);
        let mut lines = vec!["timestamp,host,address,category,success,latency_ms".to_string()];
        for ((t, v, ok), host) in &rows {
            let latency = match (ok, v) {
                (1, Some(v)) => settings_model::js_num_to_string(*v),
                _ => String::new(),
            };
            lines.push(
                [crate::logger::iso_time(*t), host.label.clone(), host.address.clone(), host.category.clone(), ok.to_string(), latency]
                    .iter()
                    .map(|s| crate::logger::csv_escape(s))
                    .collect::<Vec<_>>()
                    .join(","),
            );
        }
        (format!("\u{feff}{}\n", lines.join("\n")), rows.len())
    }

    fn web_link(&self) -> Option<Value> {
        let info = self.web().get_info();
        let running = info.get("running").and_then(Value::as_bool).unwrap_or(false);
        if running && info.get("primaryUrl").map(|v| v.is_string()).unwrap_or(false) {
            Some(info)
        } else {
            None
        }
    }

    pub fn open_web(&self) -> Result<String, String> {
        let info = self.web_link().ok_or("Web access is not running.")?;
        let url = info["primaryUrl"].as_str().unwrap_or_default().to_string();
        open::that_detached(&url).map_err(|e| e.to_string())?;
        Ok(url)
    }

    /// The link to copy: `url` when it is one of the advertised links, else the primary one.
    pub fn web_copy_link(&self, url: Option<&str>) -> Result<String, String> {
        let info = self.web_link().ok_or("Web access is not running.")?;
        let allowed = info["urls"].as_array().map(|a| a.iter().any(|e| e["url"].as_str() == url)).unwrap_or(false);
        Ok(if allowed { url.unwrap_or_default().to_string() } else { info["primaryUrl"].as_str().unwrap_or_default().to_string() })
    }

    pub fn regenerate_web_token(self: &Arc<Self>) {
        self.commit_settings(&json!({ "web": { "token": settings_model::random_token() } }));
    }

    pub fn shutdown(&self) {
        let mut runner = self.runner.lock();
        runner.generation += 1;
        for task in runner.tasks.drain(..) {
            task.abort();
        }
        drop(runner);
        self.logger.flush();
        if let Some(web) = self.web.get() {
            web.stop();
        }
    }
}
