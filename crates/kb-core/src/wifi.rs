use crate::db::WifiHealthSnapshot;
use serde::{Deserialize, Serialize};

/// Compares a Wi-Fi link-quality probe taken on the current kernel against the
/// most recent probe recorded on a different kernel. This is deliberately
/// conservative: RF conditions are not constant, so a difference in signal
/// alone is never treated as proof of a kernel regression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiHealthComparison {
    pub has_baseline: bool,
    /// "insufficient_history" | "not_comparable" | "stable" | "improved" | "degraded" | "mixed"
    pub verdict: String,
    pub current_kernel: String,
    pub current_timestamp: Option<String>,
    pub baseline_kernel: Option<String>,
    pub baseline_timestamp: Option<String>,
    pub baseline_driver: Option<String>,
    pub current_driver: String,
    pub signal_delta_db: Option<i32>,
    pub retry_ratio_delta_pct: Option<f64>,
    pub ping_avg_delta_ms: Option<f64>,
    pub ping_loss_delta_pct: Option<f64>,
    pub beacon_loss_rate_delta_per_min: Option<f64>,
    pub driver_error_delta: Option<i64>,
    pub summary: String,
}

pub fn compare_wifi_health(
    current: &WifiHealthSnapshot,
    baseline: Option<&WifiHealthSnapshot>,
) -> WifiHealthComparison {
    let mut out = WifiHealthComparison {
        has_baseline: baseline.is_some(),
        verdict: "insufficient_history".to_string(),
        current_kernel: current.kernel_release.clone(),
        current_timestamp: Some(current.timestamp.clone()),
        baseline_kernel: baseline.map(|b| b.kernel_release.clone()),
        baseline_timestamp: baseline.map(|b| b.timestamp.clone()),
        baseline_driver: baseline.map(|b| b.driver.clone()),
        current_driver: current.driver.clone(),
        signal_delta_db: None,
        retry_ratio_delta_pct: None,
        ping_avg_delta_ms: None,
        ping_loss_delta_pct: None,
        beacon_loss_rate_delta_per_min: None,
        driver_error_delta: None,
        summary: String::new(),
    };

    let Some(base) = baseline else {
        out.summary = "No probe from a different kernel is stored yet. Run a Wi-Fi quality probe on each kernel to build a comparison.".to_string();
        return out;
    };

    if base.driver != current.driver {
        out.verdict = "not_comparable".to_string();
        out.summary = format!(
            "The last probe used the `{}` driver, but the current link uses `{}`. A kernel regression cannot be inferred across different adapters or drivers.",
            base.driver, current.driver
        );
        return out;
    }

    if !base.connected
        || !current.connected
        || base.probe_seconds < 0.5
        || current.probe_seconds < 0.5
    {
        out.verdict = "insufficient_history".to_string();
        out.summary = format!(
            "A baseline exists for kernel {}, but one of the two probes was disconnected or shorter than half a second. Run a fresh probe while connected.",
            base.kernel_release
        );
        return out;
    }

    out.signal_delta_db = delta_i32(current.signal_dbm, base.signal_dbm);
    out.retry_ratio_delta_pct = delta_f64(current.retry_ratio_pct, base.retry_ratio_pct);
    out.ping_avg_delta_ms = delta_f64(current.ping_avg_ms, base.ping_avg_ms);
    out.ping_loss_delta_pct = delta_f64(current.ping_loss_pct, base.ping_loss_pct);
    out.beacon_loss_rate_delta_per_min =
        delta_f64(beacon_rate(current), beacon_rate(base));
    out.driver_error_delta = Some(
        current.driver_error_count as i64 - base.driver_error_count as i64,
    );

    let mut degrade = 0;
    let mut improve = 0;
    let mut severe = false;

    if let Some(d) = out.signal_delta_db {
        if d <= -8 {
            degrade += 1;
        }
        if d <= -12 {
            severe = true;
        }
        if d >= 5 {
            improve += 1;
        }
    }
    if let Some(d) = out.retry_ratio_delta_pct {
        if d >= 8.0 {
            degrade += 1;
        }
        if d >= 20.0 {
            severe = true;
        }
        if d <= -5.0 {
            improve += 1;
        }
    }
    if let Some(d) = out.ping_avg_delta_ms {
        if d >= 20.0
            && current
                .ping_avg_ms
                .zip(base.ping_avg_ms)
                .map(|(c, b)| b <= 0.0 || c / b >= 1.5)
                .unwrap_or(true)
        {
            degrade += 1;
        }
        if d <= -15.0 {
            improve += 1;
        }
    }
    if let Some(d) = out.ping_loss_delta_pct {
        if d >= 5.0 {
            degrade += 1;
        }
        if d >= 10.0 {
            severe = true;
        }
        if d <= -3.0 {
            improve += 1;
        }
    }
    if let Some(d) = out.beacon_loss_rate_delta_per_min {
        if d >= 1.0 {
            degrade += 1;
        }
    }
    if let Some(d) = out.driver_error_delta {
        if d >= 3 {
            degrade += 1;
        }
        if d >= 5 {
            severe = true;
        }
        if d <= -2 {
            improve += 1;
        }
    }

    out.verdict = if degrade >= 2 || (degrade >= 1 && severe) {
        "degraded".to_string()
    } else if improve >= 2 && degrade == 0 {
        "improved".to_string()
    } else if degrade == 0 && improve == 0 {
        "stable".to_string()
    } else if degrade > improve {
        "degraded".to_string()
    } else if improve > degrade {
        "improved".to_string()
    } else {
        "mixed".to_string()
    };

    let metrics = metric_deltas(&out);
    out.summary = match out.verdict.as_str() {
        "degraded" => format!(
            "Compared with kernel {} ({}) on the same `{}` driver: {}. This pattern is consistent with a driver or firmware regression, but Wi-Fi conditions are not constant — repeat both probes in the same location before treating it as proof, and keep the previous kernel available for an A/B boot test.",
            base.kernel_release,
            short_timestamp(&base.timestamp),
            base.driver,
            metrics
        ),
        "improved" => format!(
            "Compared with kernel {} ({}): {}. The link is measurably better on the current kernel.",
            base.kernel_release,
            short_timestamp(&base.timestamp),
            metrics
        ),
        "stable" => format!(
            "Compared with kernel {} ({}): no material link-quality change ({}).",
            base.kernel_release,
            short_timestamp(&base.timestamp),
            metrics
        ),
        _ => format!(
            "Compared with kernel {} ({}): mixed results ({}). Re-probe in a fixed location to separate RF variation from a real regression.",
            base.kernel_release,
            short_timestamp(&base.timestamp),
            metrics
        ),
    };

    out
}

fn delta_i32(current: Option<i32>, baseline: Option<i32>) -> Option<i32> {
    Some(current? - baseline?)
}

fn delta_f64(current: Option<f64>, baseline: Option<f64>) -> Option<f64> {
    Some(current? - baseline?)
}

fn beacon_rate(snapshot: &WifiHealthSnapshot) -> Option<f64> {
    let loss = snapshot.beacon_loss_delta? as f64;
    Some(loss / snapshot.probe_seconds.max(0.5) * 60.0)
}

fn short_timestamp(ts: &str) -> &str {
    ts.split('T').next().unwrap_or(ts)
}

fn metric_deltas(c: &WifiHealthComparison) -> String {
    let mut parts = Vec::new();
    if let Some(v) = c.signal_delta_db {
        parts.push(format!("signal {:+} dB", v));
    }
    if let Some(v) = c.retry_ratio_delta_pct {
        parts.push(format!("retry ratio {:+.1} pts", v));
    }
    if let Some(v) = c.ping_avg_delta_ms {
        parts.push(format!("gateway latency {:+.1} ms", v));
    }
    if let Some(v) = c.ping_loss_delta_pct {
        parts.push(format!("packet loss {:+.1} pts", v));
    }
    if let Some(v) = c.beacon_loss_rate_delta_per_min {
        parts.push(format!("beacon loss {:+.1}/min", v));
    }
    if let Some(v) = c.driver_error_delta {
        parts.push(format!("driver log errors {:+}", v));
    }
    if parts.is_empty() {
        "no comparable metrics".to_string()
    } else {
        parts.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(
        kernel: &str,
        driver: &str,
        connected: bool,
        signal: i32,
        retry: f64,
        ping: f64,
        loss: f64,
        errors: u32,
    ) -> WifiHealthSnapshot {
        WifiHealthSnapshot {
            id: format!("{kernel}-{driver}"),
            timestamp: "2026-12-12T10:00:00+00:00".to_string(),
            kernel_release: kernel.to_string(),
            interface: "wlan0".to_string(),
            driver: driver.to_string(),
            firmware_version: Some("test".to_string()),
            connected,
            band: Some("5 GHz".to_string()),
            frequency_mhz: Some(5180),
            signal_dbm: Some(signal),
            noise_dbm: Some(-95),
            link_quality_pct: Some(80),
            tx_bitrate_mbps: Some(433.3),
            rx_bitrate_mbps: Some(433.3),
            expected_throughput_mbps: Some(300.0),
            tx_packets_delta: Some(1000),
            tx_retries_delta: Some(10),
            tx_failed_delta: Some(0),
            beacon_loss_delta: Some(0),
            retry_ratio_pct: Some(retry),
            ping_avg_ms: Some(ping),
            ping_loss_pct: Some(loss),
            probe_seconds: 2.0,
            driver_error_count: errors,
            error_signatures_json: "[]".to_string(),
            health_score: 80,
            verdict: "healthy".to_string(),
            summary: String::new(),
        }
    }

    #[test]
    fn missing_baseline_needs_history() {
        let current = snapshot("7.0.0-44", "iwlwifi", true, -50, 1.0, 2.0, 0.0, 0);
        let cmp = compare_wifi_health(&current, None);
        assert_eq!(cmp.verdict, "insufficient_history");
        assert!(!cmp.has_baseline);
    }

    #[test]
    fn detects_cross_kernel_degradation() {
        let base = snapshot("7.0.0-43", "iwlwifi", true, -48, 2.0, 3.0, 0.0, 0);
        let current = snapshot("7.0.0-44", "iwlwifi", true, -60, 19.0, 55.0, 9.0, 4);
        let cmp = compare_wifi_health(&current, Some(&base));
        assert_eq!(cmp.verdict, "degraded");
        assert_eq!(cmp.signal_delta_db, Some(-12));
        assert!(cmp.summary.contains("7.0.0-43"));
    }

    #[test]
    fn rejects_driver_switch_as_regression() {
        let base = snapshot("7.0.0-43", "iwlwifi", true, -48, 2.0, 3.0, 0.0, 0);
        let current = snapshot("7.0.0-44", "mt7601u", true, -48, 2.0, 3.0, 0.0, 0);
        let cmp = compare_wifi_health(&current, Some(&base));
        assert_eq!(cmp.verdict, "not_comparable");
        assert!(cmp.summary.contains("different adapters"));
    }

    #[test]
    fn reports_stable_link() {
        let base = snapshot("7.0.0-43", "iwlwifi", true, -48, 2.0, 3.0, 0.0, 0);
        let current = snapshot("7.0.0-44", "iwlwifi", true, -50, 3.0, 5.0, 0.0, 0);
        let cmp = compare_wifi_health(&current, Some(&base));
        assert_eq!(cmp.verdict, "stable");
    }
}
