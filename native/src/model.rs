use serde::Serialize;

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub sent: u64,
    pub lost: u64,
    pub success: u64,
    pub sum: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub last: Option<f64>,
    pub last_ok: bool,
    pub last_t: i64,
    pub jitter_sum: f64,
    pub jitter_count: u64,
    pub prev_latency: Option<f64>,
    pub loss_streak: u64,
    pub max_loss_streak: u64,
}

/// `[timestamp, latency | null, ok ? 1 : 0]`
pub type HistoryPoint = (i64, Option<f64>, u8);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResultEvent {
    pub host_id: String,
    pub t: i64,
    pub ok: bool,
    pub latency: Option<f64>,
    pub error: Option<String>,
    pub stats: Stats,
}

pub fn host_average(st: &Stats) -> Option<f64> {
    if st.success > 0 { Some(st.sum / st.success as f64) } else { None }
}
pub fn host_jitter(st: &Stats) -> Option<f64> {
    if st.jitter_count > 0 { Some(st.jitter_sum / st.jitter_count as f64) } else { None }
}
pub fn host_loss(st: &Stats) -> f64 {
    if st.sent > 0 { (st.lost as f64 / st.sent as f64) * 100.0 } else { 0.0 }
}

pub fn quality(category: &str, latency: Option<f64>) -> &'static str {
    let Some(lat) = latency else { return "waiting" };
    let local = category == "local";
    let (excellent, good, fair) = if local { (10.0, 40.0, 100.0) } else { (30.0, 80.0, 150.0) };
    if lat <= excellent { "excellent" } else if lat <= good { "good" } else if lat <= fair { "fair" } else { "poor" }
}
