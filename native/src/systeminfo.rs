//! Port of src/systeminfo.js: default gateway / route detection and the list
//! of local IPv4 interfaces (os.networkInterfaces equivalent).

use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::process::Stdio;
use tokio::process::Command;

pub static VIRTUAL_IFACE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(vpn|radmin|mullvad|tailscale|zerotier|wireguard|openvpn|hamachi|nordlynx|surfshark|virtual|vmware|hyper-v|vethernet|loopback|tunnel|\btap\b|\btun\b)").unwrap()
});

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RouteInfo {
    pub gateway: String,
    pub interface_alias: String,
    pub metric: i64,
    pub if_index: i64,
}

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IpInfo {
    pub address: String,
    pub interface_alias: String,
    pub prefix_length: i64,
}

#[derive(Clone, Debug, Serialize, Default)]
pub struct IfaceInfo {
    pub name: String,
    pub address: String,
    #[serde(rename = "virtual")]
    pub is_virtual: bool,
}

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GatewayInfo {
    pub gateway: Option<String>,
    pub gateway_interface: Option<String>,
    pub gateway_metric: Option<i64>,
    pub local_ip: Option<String>,
    pub routes: Vec<RouteInfo>,
    pub addresses: Vec<IpInfo>,
    pub interfaces: Vec<IfaceInfo>,
    pub virtual_route_in_use: bool,
    pub detected_at: i64,
}

pub fn is_virtual(name: &str) -> bool {
    VIRTUAL_IFACE.is_match(name)
}

/// Non-internal IPv4 addresses, like Node's os.networkInterfaces().
pub fn local_interfaces() -> Vec<IfaceInfo> {
    let mut out = vec![];
    if let Ok(list) = if_addrs::get_if_addrs() {
        for iface in list {
            if iface.is_loopback() { continue; }
            if let std::net::IpAddr::V4(v4) = iface.ip() {
                let name = iface.name.clone();
                out.push(IfaceInfo { is_virtual: is_virtual(&name), name, address: v4.to_string() });
            }
        }
    }
    out
}

async fn run_powershell(script: &str) -> Option<String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = tokio::time::timeout(std::time::Duration::from_secs(8), cmd.output()).await.ok()?.ok()?;
    if !out.status.success() { return None; }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn as_array(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => vec![],
        Some(other) => vec![other.clone()],
    }
}

fn str_field(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn num_field(v: &Value, key: &str) -> i64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().map(|f| f as i64).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
        _ => 0,
    }
}

pub async fn detect_network() -> GatewayInfo {
    let script = [
        "$ErrorActionPreference = 'SilentlyContinue'",
        "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8",
        "$routes = @(Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Select-Object NextHop, InterfaceAlias, RouteMetric, ifIndex)",
        "$ips = @(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -notlike '169.254*' -and $_.IPAddress -ne '127.0.0.1' } | Select-Object IPAddress, InterfaceAlias, PrefixLength)",
        "[pscustomobject]@{ routes = $routes; ips = $ips } | ConvertTo-Json -Compress -Depth 4",
    ]
    .join("; ");

    let parsed: Option<Value> = run_powershell(&script)
        .await
        .and_then(|t| serde_json::from_str(t.trim().trim_start_matches('\u{feff}')).ok());

    let mut routes: Vec<RouteInfo> = as_array(parsed.as_ref().and_then(|p| p.get("routes")))
        .iter()
        .map(|r| RouteInfo {
            gateway: str_field(r, "NextHop"),
            interface_alias: str_field(r, "InterfaceAlias"),
            metric: num_field(r, "RouteMetric"),
            if_index: num_field(r, "ifIndex"),
        })
        .filter(|r| !r.gateway.is_empty() && r.gateway != "0.0.0.0")
        .collect();
    routes.sort_by_key(|r| r.metric);

    let ips: Vec<IpInfo> = as_array(parsed.as_ref().and_then(|p| p.get("ips")))
        .iter()
        .map(|i| IpInfo {
            address: str_field(i, "IPAddress"),
            interface_alias: str_field(i, "InterfaceAlias"),
            prefix_length: { let n = num_field(i, "PrefixLength"); if n == 0 { 24 } else { n } },
        })
        .filter(|i| !i.address.is_empty())
        .collect();

    let primary = routes
        .iter()
        .find(|r| !is_virtual(&r.interface_alias))
        .or_else(|| routes.first())
        .cloned();
    let local_ip = primary
        .as_ref()
        .and_then(|p| ips.iter().find(|i| i.interface_alias == p.interface_alias))
        .map(|i| i.address.clone());

    GatewayInfo {
        gateway: primary.as_ref().map(|p| p.gateway.clone()),
        gateway_interface: primary.as_ref().map(|p| p.interface_alias.clone()),
        gateway_metric: primary.as_ref().map(|p| p.metric),
        local_ip,
        virtual_route_in_use: primary.as_ref().map(|p| is_virtual(&p.interface_alias)).unwrap_or(false),
        routes,
        addresses: ips,
        interfaces: local_interfaces(),
        detected_at: chrono::Utc::now().timestamp_millis(),
    }
}
