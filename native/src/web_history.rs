//! Port of src/web-history.js: compact, spike-preserving history slices for
//! the web dashboard.

use crate::model::HistoryPoint;

pub const MAX_CHART_POINTS: usize = 720;

pub fn decimate_history(points: &[HistoryPoint], max_points: usize) -> Vec<HistoryPoint> {
    if points.is_empty() { return vec![]; }
    let limit = max_points.max(2);
    if points.len() <= limit { return points.to_vec(); }

    let stride = points.len() as f64 / limit as f64;
    let mut out = Vec::with_capacity(limit + 2);
    for bucket in 0..limit {
        let start = (bucket as f64 * stride).floor() as usize;
        let end = points.len().min((start + 1).max(((bucket + 1) as f64 * stride).floor() as usize));
        let mut best: Option<usize> = None;
        let mut loss: Option<usize> = None;
        for i in start..end {
            let p = &points[i];
            if p.2 == 0 && loss.is_none() { loss = Some(i); }
            if let Some(v) = p.1 {
                if best.map(|b| points[b].1.map(|bv| v > bv).unwrap_or(true)).unwrap_or(true) { best = Some(i); }
            }
        }
        let best = best.or(loss).unwrap_or(start);
        match loss {
            Some(l) if l != best => {
                out.push(points[l.min(best)]);
                out.push(points[l.max(best)]);
            }
            _ => out.push(points[best]),
        }
    }
    let tail = points[points.len() - 1];
    if out.last().map(|p| p.0) != Some(tail.0) { out.push(tail); }
    out
}

pub fn series_for_window(points: &[HistoryPoint], window_sec: i64, interval_ms: i64, max_points: usize) -> Vec<HistoryPoint> {
    if points.is_empty() { return vec![]; }
    let span = window_sec.max(1);
    let interval = interval_ms.max(250);
    let last = points[points.len() - 1].0;
    let margin = (interval * 3).min(10000).max(2500);
    let min_time = last - span * 1000 - margin;
    let mut start = points.len() - 1;
    while start > 0 && points[start - 1].0 >= min_time { start -= 1; }
    decimate_history(&points[start..], if max_points == 0 { MAX_CHART_POINTS } else { max_points })
}
