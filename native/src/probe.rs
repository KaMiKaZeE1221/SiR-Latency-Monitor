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

pub async fn probe_host(mode: &str, address: &str, port: u16, timeout_ms: u64, samples: u8) -> ProbeOutcome {
    if mode == "tcp" {
        tcp_probe(address, port, timeout_ms, samples).await
    } else {
        #[cfg(windows)]
        return icmp_probe_native(address, timeout_ms, samples).await;
        #[cfg(not(windows))]
        icmp_probe(address, timeout_ms).await
    }
}

/* ------------------------- native ICMP (Windows) ------------------------- */

/// ICMP echo through the Windows ICMP API (no ping.exe), timed with the
/// high-resolution clock. ping.exe and the API's own RoundTripTime only report
/// whole milliseconds ("time<1ms"); timing the call gives microseconds.
#[cfg(windows)]
mod native_icmp {
    use std::net::IpAddr;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{GetLastError, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2, ICMPV6_ECHO_REPLY_LH, ICMP_ECHO_REPLY, IP_DEST_HOST_UNREACHABLE,
        IP_DEST_NET_UNREACHABLE, IP_OPTION_INFORMATION, IP_REQ_TIMED_OUT, IP_SUCCESS,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET6, SOCKADDR_IN6};

    pub enum Echo {
        Reply(f64),
        Fail(&'static str),
    }

    fn status_error(status: u32) -> &'static str {
        match status {
            IP_REQ_TIMED_OUT => "timeout",
            IP_DEST_HOST_UNREACHABLE | IP_DEST_NET_UNREACHABLE | 11004 | 11005 => "unreachable",
            _ => "no-reply",
        }
    }

    fn sockaddr6(ip: std::net::Ipv6Addr, scope: u32) -> SOCKADDR_IN6 {
        let mut sa: SOCKADDR_IN6 = unsafe { std::mem::zeroed() };
        sa.sin6_family = AF_INET6;
        sa.sin6_addr.u.Byte = ip.octets();
        sa.Anonymous.sin6_scope_id = scope;
        sa
    }

    /// One blocking echo request; call from a blocking thread.
    pub fn echo(ip: IpAddr, timeout_ms: u32) -> Echo {
        let payload = [0x61u8; 32];
        let options = IP_OPTION_INFORMATION { Ttl: 128, ..unsafe { std::mem::zeroed() } };
        let mut buffer = vec![0u8; 256];
        unsafe {
            let handle = if ip.is_ipv4() { IcmpCreateFile() } else { Icmp6CreateFile() };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return Echo::Fail("ping-unavailable");
            }
            let started = Instant::now();
            let count = match ip {
                IpAddr::V4(v4) => IcmpSendEcho2(
                    handle, std::ptr::null_mut(), None, std::ptr::null(), u32::from_ne_bytes(v4.octets()),
                    payload.as_ptr().cast(), payload.len() as u16, &options,
                    buffer.as_mut_ptr().cast(), buffer.len() as u32, timeout_ms,
                ),
                IpAddr::V6(v6) => {
                    let source = sockaddr6(std::net::Ipv6Addr::UNSPECIFIED, 0);
                    let dest = sockaddr6(v6, 0);
                    Icmp6SendEcho2(
                        handle, std::ptr::null_mut(), None, std::ptr::null(), &source, &dest,
                        payload.as_ptr().cast(), payload.len() as u16, &options,
                        buffer.as_mut_ptr().cast(), buffer.len() as u32, timeout_ms,
                    )
                }
            };
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            let error = if count == 0 { GetLastError() } else { 0 };
            IcmpCloseHandle(handle);
            if count == 0 {
                return Echo::Fail(status_error(error));
            }
            let (status, rtt) = if ip.is_ipv4() {
                let reply = &*(buffer.as_ptr() as *const ICMP_ECHO_REPLY);
                (reply.Status, reply.RoundTripTime)
            } else {
                let reply = &*(buffer.as_ptr() as *const ICMPV6_ECHO_REPLY_LH);
                (reply.Status, reply.RoundTripTime)
            };
            if status != IP_SUCCESS {
                return Echo::Fail(status_error(status));
            }
            // RoundTripTime is whole milliseconds; the timed call (a few
            // microseconds of API overhead included) is the precise figure.
            let _ = rtt;
            Echo::Reply(elapsed.max(0.001))
        }
    }
}

/// Resolves `address` to an IP (literal or DNS name).
async fn resolve(address: &str) -> Option<std::net::IpAddr> {
    let trimmed = address.trim().trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = trimmed.parse::<std::net::IpAddr>() {
        return Some(ip);
    }
    let mut addrs = tokio::net::lookup_host((trimmed, 0)).await.ok()?;
    let all: Vec<_> = addrs.by_ref().collect();
    all.iter().find(|a| a.is_ipv4()).or(all.first()).map(|a| a.ip())
}

/// ICMP with sub-millisecond timing. In precision mode the fastest of
/// `samples` echoes is kept. Falls back to ping.exe if the API is unavailable.
#[cfg(windows)]
pub async fn icmp_probe_native(address: &str, timeout_ms: u64, samples: u8) -> ProbeOutcome {
    let Some(ip) = resolve(address).await else {
        return ProbeOutcome::fail("dns");
    };
    let wait = timeout_ms.clamp(250, 60_000) as u32;
    let samples = samples.max(1);
    let result = tokio::task::spawn_blocking(move || {
        let mut best: Option<f64> = None;
        let mut last_error = "no-reply";
        for i in 0..samples {
            match native_icmp::echo(ip, wait) {
                native_icmp::Echo::Reply(ms) => best = Some(best.map_or(ms, |b: f64| b.min(ms))),
                native_icmp::Echo::Fail("ping-unavailable") => return Err(()),
                native_icmp::Echo::Fail(error) => {
                    last_error = error;
                    // A lost first probe is a loss; extra samples only refine a reply.
                    if i == 0 {
                        break;
                    }
                }
            }
        }
        Ok(best.ok_or(last_error))
    })
    .await;
    match result {
        Ok(Ok(Ok(ms))) => ProbeOutcome { ok: true, latency: Some(round3(ms)), error: None },
        Ok(Ok(Err(error))) => ProbeOutcome::fail(error),
        _ => icmp_probe(address, timeout_ms).await,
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

#[cfg(all(test, windows))]
mod native_tests {
    #[tokio::test]
    async fn loopback_is_sub_millisecond() {
        let r = super::icmp_probe_native("127.0.0.1", 1000, 3).await;
        println!("loopback {:?}", r);
        assert!(r.ok);
        let ms = r.latency.unwrap();
        assert!(ms > 0.0 && ms < 1.0, "{ms}");
        let v6 = super::icmp_probe_native("::1", 1000, 1).await;
        println!("ipv6 loopback {:?}", v6);
        assert!(v6.ok);
        let bad = super::icmp_probe_native("no-such-host.invalid", 1000, 1).await;
        assert_eq!(bad.error.as_deref(), Some("dns"));
    }

    #[tokio::test]
    #[ignore]
    async fn live_targets() {
        for a in ["192.168.50.1", "1.1.1.1", "8.8.8.8", "10.255.255.1"] {
            println!("{a}: {:?}", super::icmp_probe_native(a, 1000, 3).await);
        }
    }
}
