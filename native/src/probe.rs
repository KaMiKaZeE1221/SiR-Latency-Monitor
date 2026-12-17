//! Port of src/probe.js: ICMP via the system ping utility and TCP connect
//! timing (fastest of N samples in precision mode).

use once_cell::sync::Lazy;
use regex::Regex;
use std::process::Stdio;
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio::time::{timeout, Duration, Instant};

#[derive(Clone, Debug)]
pub struct ProbeOutcome {
    pub ok: bool,
    pub latency: Option<f64>,
    pub error: Option<String>,
}

impl ProbeOutcome {
    fn fail(error: &str) -> Self {
        Self { ok: false, latency: None, error: Some(error.to_string()) }
    }
}

static TTL_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)TTL[=:]\s*\d+").unwrap());
static OP_MS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)([=<])\s*([\d.,]+)\s*ms").unwrap());
static MS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)([\d.,]+)\s*ms").unwrap());
static DNS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(unknown host|could not find host|name or service not known|cannot resolve)").unwrap());
static UNREACH_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(unreachable|inaccessible|not reachable|nicht erreichbar|injoignable)").unwrap());
static TIMEOUT_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"(timed out|timeout|zeitüberschreitung|délai)").unwrap());

/// JS `parseFloat` on a string like "12,5" after replacing the first comma.
fn parse_float_prefix(text: &str) -> f64 {
    let s = text.replacen(',', ".", 1);
    let mut end = 0;
    let mut seen_dot = false;
    for (i, c) in s.char_indices() {
        if c.is_ascii_digit() { end = i + 1; continue; }
        if c == '.' && !seen_dot { seen_dot = true; continue; }
        break;
    }
    if end == 0 { return f64::NAN; }
    s[..end].parse::<f64>().unwrap_or(f64::NAN)
}

/// `Some(Some(ms))` reply with time, `Some(None)` reply without a usable time,
/// `None` no reply line at all.
pub fn parse_ping_latency(stdout: &str) -> Option<Option<f64>> {
    let reply = stdout.split('\n').map(|l| l.trim_end_matches('\r')).find(|l| TTL_RE.is_match(l))?;
    let mut value = if let Some(c) = OP_MS_RE.captures(reply) {
        let v = parse_float_prefix(&c[2]);
        if &c[1] == "<" { v / 2.0 } else { v }
    } else if let Some(c) = MS_RE.captures(reply) {
        parse_float_prefix(&c[1])
    } else {
        return Some(None);
    };
    if !value.is_finite() || value < 0.0 { return Some(None); }
    value = (value * 100.0 + 0.5).floor() / 100.0;
    Some(Some(value))
}

#[cfg(windows)]
fn decode_console(bytes: &[u8]) -> String {
    // ping.exe writes in the OEM code page; numbers and the TTL marker are
    // ASCII, so a lossy decode is enough for parsing.
    String::from_utf8_lossy(bytes).into_owned()
}
#[cfg(not(windows))]
fn decode_console(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub async fn icmp_probe(address: &str, timeout_ms: u64) -> ProbeOutcome {
    let args: Vec<String> = if cfg!(windows) {
        vec!["-n".into(), "1".into(), "-w".into(), timeout_ms.max(500).to_string(), address.into()]
    } else if cfg!(target_os = "macos") {
        vec!["-c".into(), "1".into(), "-W".into(), timeout_ms.max(1000).to_string(), address.into()]
    } else {
        vec!["-c".into(), "1".into(), "-W".into(), ((timeout_ms as f64) / 1000.0).ceil().max(1.0).to_string(), address.into()]
    };
    let mut cmd = Command::new(if cfg!(windows) { "ping.exe" } else { "ping" });
    cmd.args(&args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return ProbeOutcome::fail("ping-unavailable"),
    };
    let kill_after = Duration::from_millis((timeout_ms + 4000).max(1500));
    let out = match timeout(kill_after, child.wait_with_output()).await {
        Ok(Ok(o)) => o,
        Ok(Err(_)) => return ProbeOutcome::fail("ping-unavailable"),
        Err(_) => return ProbeOutcome::fail("timeout"),
    };
    let stdout = decode_console(&out.stdout);
    let stderr = decode_console(&out.stderr);
    match parse_ping_latency(&stdout) {
        Some(Some(lat)) => return ProbeOutcome { ok: true, latency: Some(lat), error: None },
        Some(None) => return ProbeOutcome { ok: true, latency: None, error: None },
        None => {}
    }
    let text = format!("{}\n{}", stdout, stderr).to_lowercase();
    let error = if DNS_RE.is_match(&text) {
        "dns"
    } else if UNREACH_RE.is_match(&text) {
        "unreachable"
    } else if TIMEOUT_RE.is_match(&text) {
        "timeout"
    } else {
        "no-reply"
    };
    ProbeOutcome::fail(error)
}

fn round3(ms: f64) -> f64 {
    (ms * 1000.0 + 0.5).floor() / 1000.0
}

async fn tcp_attempt(address: &str, port: u16, timeout_ms: u64) -> ProbeOutcome {
    let target = if address.contains(':') && !address.starts_with('[') {
        format!("[{}]:{}", address, port)
    } else {
        format!("{}:{}", address, port)
    };
    let started = Instant::now();
    match timeout(Duration::from_millis(timeout_ms.max(300)), TcpStream::connect(target.as_str())).await {
        Ok(Ok(stream)) => {
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            let _ = stream.set_nodelay(true);
            drop(stream);
            ProbeOutcome { ok: true, latency: Some(round3(elapsed)), error: None }
        }
        Ok(Err(e)) => {
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            let raw = e.raw_os_error().unwrap_or(0);
            let msg = e.to_string().to_lowercase();
            // ECONNREFUSED: the host answered, which is a valid round trip.
            if e.kind() == std::io::ErrorKind::ConnectionRefused || raw == 10061 || raw == 111 {
                return ProbeOutcome { ok: true, latency: Some(round3(elapsed)), error: Some("refused".into()) };
            }
            let error = if raw == 11001 || raw == 11002 || raw == 11004 || msg.contains("no such host") || msg.contains("not known")
                || msg.contains("failed to lookup") || msg.contains("nodename nor servname")
            {
                "dns".to_string()
            } else if raw == 10065 || raw == 10051 || raw == 113 || raw == 101 || e.kind() == std::io::ErrorKind::HostUnreachable
                || e.kind() == std::io::ErrorKind::NetworkUnreachable
            {
                "unreachable".to_string()
            } else if e.kind() == std::io::ErrorKind::TimedOut || raw == 10060 {
                "timeout".to_string()
            } else if e.kind() == std::io::ErrorKind::ConnectionReset || raw == 10054 {
                "econnreset".to_string()
            } else {
                "error".to_string()
            };
            ProbeOutcome { ok: false, latency: None, error: Some(error) }
        }
        Err(_) => ProbeOutcome::fail("timeout"),
    }
}

pub async fn tcp_probe(address: &str, port: u16, timeout_ms: u64, samples: u8) -> ProbeOutcome {
    let samples = samples.clamp(1, 5);
    let first = tcp_attempt(address, port, timeout_ms).await;
    if !first.ok || samples == 1 { return first; }
    let mut results = vec![first];
    for _ in 1..samples {
        let next = tcp_attempt(address, port, timeout_ms).await;
        if next.ok { results.push(next); }
    }
    let mut best = results[0].clone();
    for candidate in results.into_iter().skip(1) {
        let Some(c) = candidate.latency else { continue };
        if best.latency.map(|b| c < b).unwrap_or(true) { best = candidate; }
    }
    best
}

pub async fn probe_host(mode: &str, address: &str, port: u16, timeout_ms: u64, tcp_samples: u8) -> ProbeOutcome {
    if mode == "tcp" {
        tcp_probe(address, port, timeout_ms, tcp_samples).await
    } else {
        icmp_probe(address, timeout_ms).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_windows_ping() {
        let out = "Pinging 1.1.1.1 with 32 bytes of data:\r\nReply from 1.1.1.1: bytes=32 time=12ms TTL=57\r\n";
        assert_eq!(parse_ping_latency(out), Some(Some(12.0)));
        let out = "Reply from 127.0.0.1: bytes=32 time<1ms TTL=128\r\n";
        assert_eq!(parse_ping_latency(out), Some(Some(0.5)));
        let out = "Request timed out.\r\n";
        assert_eq!(parse_ping_latency(out), None);
        let out = "64 bytes from 1.1.1.1: icmp_seq=1 ttl=57 time=11.4 ms\n";
        assert_eq!(parse_ping_latency(out), Some(Some(11.4)));
    }
}
