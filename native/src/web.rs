//! Port of src/web.js: the optional read-only web dashboard + JSON API.

use crate::systeminfo::local_interfaces;
use axum::body::Body;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode};
use axum::response::Response;
use axum::Router;
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

pub const DEFAULT_PORT: u16 = 8675;
const COOKIE_NAME: &str = "sir_latency_token";
const ACCESS_LOG_LIMIT: usize = 120;
const DASHBOARD_HTML: &str = include_str!("../assets/web-dashboard.html");
const FAVICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

static RUNTIME: std::sync::OnceLock<tokio::runtime::Handle> = std::sync::OnceLock::new();

/// The tokio runtime the web server runs on (set once at startup).
pub fn set_runtime(handle: tokio::runtime::Handle) {
    let _ = RUNTIME.set(handle);
}

#[derive(Clone, Debug, PartialEq)]
pub struct WebConfig {
    pub enabled: bool,
    pub scope: String,
    pub port: u16,
    pub token: String,
}

impl Default for WebConfig {
    fn default() -> Self {
        Self { enabled: false, scope: "lan".into(), port: DEFAULT_PORT, token: String::new() }
    }
}

pub type SnapshotFn = Arc<dyn Fn() -> Value + Send + Sync>;
pub type InfoFn = Arc<dyn Fn(Value) + Send + Sync>;

struct Inner {
    config: WebConfig,
    configured: bool,
    /// Present while a server is bound or binding; identifies the instance.
    server_id: Option<u64>,
    shutdown: Option<oneshot::Sender<()>>,
    started_at: Option<i64>,
    last_error: Option<String>,
    revision: u64,
    next_id: u64,
    access_log: Vec<Value>,
}

#[derive(Clone)]
pub struct WebServer {
    inner: Arc<Mutex<Inner>>,
    snapshot: SnapshotFn,
    on_info: Arc<Mutex<Option<InfoFn>>>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn normalize_address(addr: &str) -> String {
    let mut v = addr.trim().to_string();
    if let Some(s) = v.strip_prefix("::ffff:") { v = s.to_string(); }
    if let Some(i) = v.find('%') { v.truncate(i); }
    v
}

pub fn is_lan_address(address: &str) -> bool {
    let value = normalize_address(address);
    match value.parse::<IpAddr>() {
        Ok(IpAddr::V4(v4)) => {
            let p = v4.octets();
            p[0] == 10 || p[0] == 127 || (p[0] == 169 && p[1] == 254) || (p[0] == 172 && (16..=31).contains(&p[1])) || (p[0] == 192 && p[1] == 168)
        }
        Ok(IpAddr::V6(_)) => {
            let lower = value.to_lowercase();
            if lower == "::1" { return true; }
            let re_ula = regex::Regex::new(r"^f[cd][0-9a-f]{0,2}:").unwrap();
            let re_ll = regex::Regex::new(r"^fe[89ab][0-9a-f]{0,2}:").unwrap();
            re_ula.is_match(&lower) || re_ll.is_match(&lower)
        }
        Err(_) => false,
    }
}

fn tokens_match(expected: &str, given: &str) -> bool {
    if expected.is_empty() || given.is_empty() { return false; }
    let (a, b) = (expected.as_bytes(), given.as_bytes());
    if a.len() != b.len() { return false; }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn read_cookie(headers: &HeaderMap, name: &str) -> String {
    let header = headers.get_all("cookie").iter().filter_map(|v| v.to_str().ok()).collect::<Vec<_>>().join("; ");
    for part in header.split(';') {
        let Some(index) = part.find('=') else { continue };
        if part[..index].trim() == name {
            return urlencoding::decode(part[index + 1..].trim()).map(|s| s.into_owned()).unwrap_or_default();
        }
    }
    String::new()
}

pub fn web_urls(config: &WebConfig) -> Vec<Value> {
    let token = if config.token.is_empty() { String::new() } else { format!("?token={}", urlencoding::encode(&config.token)) };
    let mut seen = std::collections::HashSet::new();
    let mut urls = vec![];
    let mut add = |label: &str, host: &str| {
        if host.is_empty() || !seen.insert(host.to_string()) { return; }
        let printable = if host.parse::<std::net::Ipv6Addr>().is_ok() { format!("[{}]", host) } else { host.to_string() };
        urls.push(json!({ "label": label, "host": host, "url": format!("http://{}:{}/{}", printable, config.port, token) }));
    };
    let interfaces = local_interfaces();
    for iface in interfaces.iter().filter(|i| !i.is_virtual) { add(&iface.name, &iface.address); }
    // Virtual/VPN addresses are only advertised when WAN scope is on.
    if config.scope == "wan" {
        for iface in interfaces.iter().filter(|i| i.is_virtual) { add(&iface.name, &iface.address); }
    }
    add("Loopback", "127.0.0.1");
    urls
}

fn dashboard_html(appearance: Option<&Value>) -> String {
    let theme = if appearance.and_then(|a| a.get("theme")).and_then(Value::as_str) == Some("light") { "light" } else { "dark" };
    let mut css = String::new();
    if let Some(vars) = appearance.and_then(|a| a.get("vars")).and_then(Value::as_object) {
        let decls: String = vars
            .iter()
            .filter(|(k, v)| k.starts_with("--") && k.len() > 2 && k[2..].chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && v.is_string())
            .map(|(k, v)| format!("{}:{};", k, v.as_str().unwrap()))
            .collect();
        if !decls.is_empty() { css = format!("html[data-theme]{{{}}}", decls); }
    }
    DASHBOARD_HTML.replacen("__NETPULSE_THEME__", theme, 1).replacen("__NETPULSE_APPEARANCE_VARS__", &css, 1)
}

fn unauthorized_page() -> String {
    [
        "<!doctype html>",
        "<meta charset=\"utf-8\">",
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
        "<title>SiR Latency Monitor - access key required</title>",
        "<style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0a0b0d;color:#e8eaed;font:14px/1.6 \"Segoe UI\",system-ui,sans-serif}main{max-width:420px;padding:32px;text-align:center}h1{font-size:20px;margin:0 0 8px}p{color:#9aa1ab;margin:0}code{display:inline-block;margin-top:14px;padding:5px 8px;border-radius:6px;background:#14161a;color:#cbd5e1}</style>",
        "<main><h1>Access key required</h1><p>Open the link shown in SiR Latency Monitor &rarr; Settings &rarr; Web access.</p><code>?token=&lt;key&gt;</code></main>",
    ]
    .join("")
}

fn send(method: &Method, status: u16, content_type: &str, body: Vec<u8>, extra: &[(&str, String)]) -> Response {
    let mut builder = Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::OK))
        .header("Content-Type", content_type)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-Frame-Options", "DENY")
        .header("Referrer-Policy", "no-referrer")
        .header("Content-Security-Policy", "default-src 'none'; connect-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
    for (k, v) in extra {
        if let Ok(hv) = HeaderValue::from_str(v) { builder = builder.header(*k, hv); }
    }
    let body = if *method == Method::HEAD { Body::empty() } else { Body::from(body) };
    builder.body(body).unwrap()
}

impl WebServer {
    pub fn new(snapshot: SnapshotFn) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                config: WebConfig::default(),
                configured: false,
                server_id: None,
                shutdown: None,
                started_at: None,
                last_error: None,
                revision: 0,
                next_id: 0,
                access_log: vec![],
            })),
            snapshot,
            on_info: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_on_info(&self, cb: impl Fn(Value) + Send + Sync + 'static) {
        *self.on_info.lock().unwrap() = Some(Arc::new(cb));
    }

    fn emit(&self) {
        let info = self.get_info();
        let cb = self.on_info.lock().unwrap().clone();
        if let Some(cb) = cb { cb(info); }
    }

    pub fn configure(&self, raw: &crate::settings_model::WebCfg) -> Value {
        let next = WebConfig {
            enabled: raw.enabled,
            scope: if raw.scope == "wan" { "wan".into() } else { "lan".into() },
            port: if raw.port == 0 { DEFAULT_PORT } else { raw.port },
            token: raw.token.clone(),
        };
        let restart = {
            let mut g = self.inner.lock().unwrap();
            let same = g.configured && g.config == next;
            g.config = next.clone();
            g.configured = true;
            !(same && (!next.enabled || g.server_id.is_some()))
        };
        if restart { self.restart(); }
        self.get_info()
    }

    fn restart(&self) {
        let enabled = {
            let mut g = self.inner.lock().unwrap();
            g.revision += 1;
            Self::stop_server(&mut g);
            g.config.enabled
        };
        if !enabled {
            self.emit();
            return;
        }
        self.start_server();
    }

    fn stop_server(g: &mut Inner) {
        g.server_id = None;
        g.started_at = None;
        if let Some(tx) = g.shutdown.take() { let _ = tx.send(()); }
    }

    pub fn stop(&self) {
        {
            let mut g = self.inner.lock().unwrap();
            g.revision += 1;
            Self::stop_server(&mut g);
        }
        self.emit();
    }

    fn start_server(&self) {
        let (id, port) = {
            let mut g = self.inner.lock().unwrap();
            g.next_id += 1;
            let id = g.next_id;
            g.server_id = Some(id);
            g.started_at = None;
            g.last_error = None;
            (id, g.config.port)
        };
        let this = self.clone();
        let Some(runtime) = RUNTIME.get() else { return };
        runtime.spawn(async move {
            let addr = SocketAddr::from(([0, 0, 0, 0], port));
            match tokio::net::TcpListener::bind(addr).await {
                Ok(listener) => {
                    let (tx, rx) = oneshot::channel::<()>();
                    {
                        let mut g = this.inner.lock().unwrap();
                        if g.server_id != Some(id) { return; }
                        g.shutdown = Some(tx);
                        g.started_at = Some(now_ms());
                        g.last_error = None;
                        g.revision += 1;
                    }
                    this.emit();
                    let app = Router::new().fallback(handle).with_state(this.clone());
                    let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
                        .with_graceful_shutdown(async move { let _ = rx.await; })
                        .await;
                }
                Err(err) => {
                    {
                        let mut g = this.inner.lock().unwrap();
                        if g.server_id != Some(id) { return; }
                        g.last_error = Some(if err.kind() == std::io::ErrorKind::AddrInUse
                            || err.raw_os_error() == Some(10048)
                            || err.raw_os_error() == Some(10013)
                        {
                            format!("Port {} is already in use.", port)
                        } else {
                            err.to_string()
                        });
                        g.server_id = None;
                        g.started_at = None;
                        g.revision += 1;
                    }
                    this.emit();
                }
            }
        });
    }

    pub fn get_info(&self) -> Value {
        let g = self.inner.lock().unwrap();
        let running = g.server_id.is_some() && g.started_at.is_some() && g.last_error.is_none();
        let urls = web_urls(&g.config);
        let primary = urls.first().and_then(|u| u.get("url")).cloned().unwrap_or(Value::Null);
        json!({
            "enabled": g.config.enabled,
            "running": running,
            "scope": g.config.scope,
            "port": g.config.port,
            "token": g.config.token,
            "urls": urls,
            "primaryUrl": primary,
            "error": g.last_error,
            "startedAt": g.started_at,
            "revision": g.revision
        })
    }

    fn note(&self, method: &Method, path: &str, status: u16, remote: &str) {
        let mut g = self.inner.lock().unwrap();
        g.access_log.push(json!({
            "t": now_ms(),
            "remote": if remote.is_empty() { "unknown" } else { remote },
            "method": method.as_str(),
            "path": path,
            "status": status
        }));
        while g.access_log.len() > ACCESS_LOG_LIMIT { g.access_log.remove(0); }
    }
}

async fn handle(State(server): State<WebServer>, ConnectInfo(addr): ConnectInfo<SocketAddr>, req: Request<Body>) -> Response {
    let remote = normalize_address(&addr.ip().to_string());
    let method = req.method().clone();
    let config = server.inner.lock().unwrap().config.clone();
    let raw_uri = req.uri().to_string();
    let parsed = url::Url::parse("http://sir-latency.local").and_then(|base| base.join(&raw_uri));
    let path = parsed.as_ref().map(|u| u.path().to_string()).unwrap_or_else(|_| "/".into());

    // LAN mode is enforced by source address as well as by the access key.
    if config.scope != "wan" && !is_lan_address(&remote) {
        server.note(&method, &path, 403, &remote);
        return send(&method, 403, "text/plain; charset=utf-8", b"Forbidden - SiR Latency Monitor web access is limited to the local network.".to_vec(), &[]);
    }

    if method != Method::GET && method != Method::HEAD {
        server.note(&method, &path, 405, &remote);
        return send(&method, 405, "text/plain; charset=utf-8", b"Method not allowed.".to_vec(), &[("Allow", "GET, HEAD".into())]);
    }

    let Ok(url) = parsed else {
        server.note(&method, &path, 400, &remote);
        return send(&method, 400, "text/plain; charset=utf-8", b"Bad request.".to_vec(), &[]);
    };

    let query_token = url.query_pairs().find(|(k, _)| k == "token").map(|(_, v)| v.into_owned()).unwrap_or_default();
    let header_token = req.headers().get("x-sir-latency-token").or_else(|| req.headers().get("x-netpulse-token")).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let cookie_token = read_cookie(req.headers(), COOKIE_NAME);
    let supplied = [&query_token, &header_token, &cookie_token].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or_default();
    if !tokens_match(&config.token, &supplied) {
        server.note(&method, &path, 401, &remote);
        return send(&method, 401, "text/html; charset=utf-8", unauthorized_page().into_bytes(), &[("WWW-Authenticate", "SiR-Latency-Monitor-Access-Key".into())]);
    }

    match url.path() {
        "/" | "/index.html" => {
            let snapshot = (server.snapshot)();
            server.note(&method, &path, 200, &remote);
            let mut extra = vec![];
            if !query_token.is_empty() {
                extra.push(("Set-Cookie", format!("{}={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000", COOKIE_NAME, urlencoding::encode(&config.token))));
            }
            send(&method, 200, "text/html; charset=utf-8", dashboard_html(snapshot.get("appearance")).into_bytes(), &extra)
        }
        "/api/status" => {
            let mut snapshot = (server.snapshot)();
            if let Some(obj) = snapshot.as_object_mut() {
                obj.insert("web".into(), json!({ "scope": config.scope, "port": config.port, "generatedAt": now_ms() }));
            }
            server.note(&method, &path, 200, &remote);
            send(&method, 200, "application/json; charset=utf-8", snapshot.to_string().into_bytes(), &[])
        }
        "/favicon.ico" | "/favicon.png" => {
            server.note(&method, &path, 200, &remote);
            send(&method, 200, "image/png", FAVICON_PNG.to_vec(), &[])
        }
        _ => {
            server.note(&method, &path, 404, &remote);
            send(&method, 404, "text/plain; charset=utf-8", b"Not found.".to_vec(), &[])
        }
    }
}
