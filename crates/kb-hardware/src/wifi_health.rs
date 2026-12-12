//! Real Wi-Fi link-quality collection and cross-kernel comparison.
//!
//! The goal is to distinguish a configuration fault (power saving, coexistence,
//! regulatory settings) from a driver/firmware regression after a kernel
//! update. Nothing here claims to measure internet throughput: the negotiated
//! PHY rate is reported as a negotiated rate, and the only active network test
//! is a short ICMP probe to the local default gateway.

use anyhow::Context;
use chrono::Utc;
use kb_core::{
    compare_wifi_health, read_sysfs_trimmed, run_cmd_capture, KnowledgeStore, WifiHealthComparison,
    WifiHealthSnapshot,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiInterfaceSummary {
    pub name: String,
    pub driver: String,
    pub connected: bool,
    pub signal_dbm: Option<i32>,
    pub band: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingSummary {
    pub transmitted: u32,
    pub received: u32,
    pub loss_pct: f64,
    pub avg_ms: Option<f64>,
    pub min_ms: Option<f64>,
    pub max_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiLinkDetails {
    pub interface: String,
    pub driver: String,
    pub firmware_version: Option<String>,
    pub ssid: Option<String>,
    pub signal_dbm: Option<i32>,
    pub signal_avg_dbm: Option<i32>,
    pub connected_seconds: Option<u64>,
    pub gateway: Option<String>,
    pub ping: Option<PingSummary>,
    pub error_signatures: Vec<String>,
    pub kernel_log_available: bool,
    pub candidates: Vec<WifiInterfaceSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiLinkSample {
    pub snapshot: WifiHealthSnapshot,
    pub details: WifiLinkDetails,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiProbeReport {
    pub snapshot: WifiHealthSnapshot,
    pub comparison: WifiHealthComparison,
    pub details: WifiLinkDetails,
}

#[derive(Debug, Default, Clone)]
struct ParsedLink {
    connected: bool,
    ssid: Option<String>,
    frequency_mhz: Option<u32>,
    signal_dbm: Option<i32>,
    tx_bitrate_mbps: Option<f64>,
    rx_bitrate_mbps: Option<f64>,
}

#[derive(Debug, Default, Clone, Copy)]
struct StationCounters {
    tx_packets: Option<u64>,
    tx_retries: Option<u64>,
    tx_failed: Option<u64>,
    beacon_loss: Option<u64>,
    signal_avg_dbm: Option<i32>,
    connected_seconds: Option<u64>,
}

#[derive(Debug, Default, Clone)]
struct EthtoolInfo {
    driver: String,
    firmware_version: Option<String>,
}

/// Collect a Wi-Fi link sample without persisting it. `deep` enables the
/// two-second counter window and the local gateway ping; the default is cheap
/// enough to run from a normal diagnostic scan.
pub fn collect_wifi_link(deep: bool) -> Option<WifiLinkSample> {
    let interfaces = list_managed_interfaces();
    if interfaces.is_empty() {
        return None;
    }

    let default_gateway = read_default_gateway();
    let default_iface = read_default_iface();
    let mut candidates = Vec::new();

    for iface in &interfaces {
        let link = read_link(iface);
        let info = read_ethtool_info(iface);
        candidates.push(WifiInterfaceSummary {
            name: iface.clone(),
            driver: info.driver.clone(),
            connected: link.connected,
            signal_dbm: link.signal_dbm,
            band: link.frequency_mhz.map(band_from_frequency),
        });
    }

    let chosen = candidates
        .iter()
        .filter(|c| c.connected)
        .find(|c| default_iface.as_deref() == Some(c.name.as_str()))
        .or_else(|| {
            candidates
                .iter()
                .filter(|c| c.connected)
                .max_by_key(|c| c.signal_dbm.unwrap_or(i32::MIN))
        })
        .or_else(|| candidates.first())?;

    let interface = chosen.name.clone();
    let link = read_link(&interface);
    let ethtool = read_ethtool_info(&interface);
    let counters_before = if link.connected {
        read_station_counters(&interface)
    } else {
        None
    };

    let mut counters_after = counters_before;
    let mut probe_seconds = 0.0;
    if deep && link.connected {
        std::thread::sleep(Duration::from_secs(2));
        counters_after = read_station_counters(&interface);
        probe_seconds = 2.0;
    }

    let mut ping = None;
    if deep && link.connected {
        if let Some(gateway) = default_gateway.as_deref() {
            ping = ping_gateway(gateway);
        }
    }

    let (error_count, error_signatures, log_available) = if deep {
        read_driver_errors(&ethtool.driver)
    } else {
        (0, Vec::new(), true)
    };

    let (tx_packets_delta, tx_retries_delta, tx_failed_delta, beacon_loss_delta, retry_ratio_pct) =
        if deep && link.connected {
            counter_deltas(counters_before, counters_after)
        } else if let Some(c) = counters_before {
            (
                None,
                None,
                None,
                None,
                ratio(c.tx_retries, c.tx_packets),
            )
        } else {
            (None, None, None, None, None)
        };

    let signal_avg = counters_after.and_then(|c| c.signal_avg_dbm);
    let connected_seconds = counters_after.and_then(|c| c.connected_seconds);
    let kernel_release = read_sysfs_trimmed("/proc/sys/kernel/osrelease")
        .unwrap_or_else(|| "unknown".to_string());
    let band = link.frequency_mhz.map(band_from_frequency);
    let expected_throughput = link
        .tx_bitrate_mbps
        .zip(link.rx_bitrate_mbps)
        .map(|(tx, rx)| (tx.min(rx) * 0.5 * 10.0).round() / 10.0);

    let (health_score, verdict, summary) = score_link(
        link.connected,
        link.signal_dbm.or(signal_avg),
        band.as_deref(),
        retry_ratio_pct,
        ping.as_ref(),
        beacon_loss_delta,
        probe_seconds,
        &ethtool.driver,
        error_count,
    );

    let snapshot = WifiHealthSnapshot {
        id: Uuid::new_v4().to_string(),
        timestamp: Utc::now().to_rfc3339(),
        kernel_release,
        interface: interface.clone(),
        driver: ethtool.driver.clone(),
        firmware_version: ethtool.firmware_version.clone(),
        connected: link.connected,
        band,
        frequency_mhz: link.frequency_mhz,
        signal_dbm: link.signal_dbm,
        noise_dbm: None,
        link_quality_pct: link.signal_dbm.map(quality_from_signal),
        tx_bitrate_mbps: link.tx_bitrate_mbps,
        rx_bitrate_mbps: link.rx_bitrate_mbps,
        expected_throughput_mbps: expected_throughput,
        tx_packets_delta,
        tx_retries_delta,
        tx_failed_delta,
        beacon_loss_delta,
        retry_ratio_pct,
        ping_avg_ms: ping.as_ref().and_then(|p| p.avg_ms),
        ping_loss_pct: ping.as_ref().map(|p| p.loss_pct),
        probe_seconds,
        driver_error_count: error_count,
        error_signatures_json: serde_json::to_string(&error_signatures)
            .unwrap_or_else(|_| "[]".to_string()),
        health_score,
        verdict: verdict.to_string(),
        summary: summary.clone(),
    };

    Some(WifiLinkSample {
        snapshot,
        details: WifiLinkDetails {
            interface,
            driver: ethtool.driver,
            firmware_version: ethtool.firmware_version,
            ssid: link.ssid,
            signal_dbm: link.signal_dbm,
            signal_avg_dbm: signal_avg,
            connected_seconds,
            gateway: default_gateway,
            ping,
            error_signatures,
            kernel_log_available: log_available,
            candidates,
        },
    })
}

/// Run a probe and persist it in SQLite, then compare it with the most recent
/// probe recorded on a different kernel using the same driver.
pub fn probe_wifi_health(
    store: &KnowledgeStore,
    deep: bool,
) -> anyhow::Result<WifiProbeReport> {
    let sample = collect_wifi_link(deep)
        .context("no Wi-Fi interface was found (iw returned no managed interfaces)")?;
    store.save_wifi_health_snapshot(&sample.snapshot)?;

    let baseline = store
        .latest_wifi_snapshot_other_kernel(
            &sample.snapshot.kernel_release,
            Some(sample.snapshot.driver.as_str()),
        )
        .unwrap_or(None);

    let comparison = compare_wifi_health(&sample.snapshot, baseline.as_ref());

    Ok(WifiProbeReport {
        snapshot: sample.snapshot,
        comparison,
        details: sample.details,
    })
}

fn list_managed_interfaces() -> Vec<String> {
    let Some(out) = run_cmd_capture("iw", &["dev"]) else {
        return Vec::new();
    };
    parse_iw_dev(&out)
}

fn parse_iw_dev(out: &str) -> Vec<String> {
    let mut interfaces = Vec::new();
    let mut current: Option<String> = None;
    for line in out.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Interface ") {
            current = Some(rest.trim().to_string());
        } else if line.starts_with("type ") {
            let kind = line.trim_start_matches("type ").trim();
            if kind == "managed" {
                if let Some(name) = current.take() {
                    interfaces.push(name);
                }
            } else {
                current = None;
            }
        }
    }
    interfaces
}

fn read_link(interface: &str) -> ParsedLink {
    let Some(out) = run_cmd_capture("iw", &["dev", interface, "link"]) else {
        return ParsedLink::default();
    };
    parse_iw_link(&out)
}

fn read_station_counters(interface: &str) -> Option<StationCounters> {
    let out = run_cmd_capture("iw", &["dev", interface, "station", "dump"])?;
    parse_station_dump(&out)
}

fn read_ethtool_info(interface: &str) -> EthtoolInfo {
    let mut info = match run_cmd_capture("ethtool", &["-i", interface]) {
        Some(out) => parse_ethtool_i(&out),
        None => EthtoolInfo {
            driver: "unknown".to_string(),
            firmware_version: None,
        },
    };
    if info.driver == "unknown" {
        // ethtool is not guaranteed on minimal systems; the sysfs driver
        // symlink still names the module that owns the interface.
        if let Ok(target) = std::fs::read_link(format!("/sys/class/net/{interface}/device/driver")) {
            if let Some(name) = target.file_name() {
                info.driver = name.to_string_lossy().to_string();
            }
        }
    }
    info
}

fn read_default_gateway() -> Option<String> {
    let out = run_cmd_capture("ip", &["route", "show", "default"])?;
    parse_default_gateway(&out)
}

fn read_default_iface() -> Option<String> {
    let out = run_cmd_capture("ip", &["route", "show", "default"])?;
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        while let Some(part) = parts.next() {
            if part == "dev" {
                return parts.next().map(|s| s.to_string());
            }
        }
    }
    None
}

fn ping_gateway(gateway: &str) -> Option<PingSummary> {
    let out = run_cmd_capture(
        "ping",
        &["-n", "-c", "4", "-W", "2", "-i", "0.2", gateway],
    )?;
    parse_ping(&out)
}

fn read_driver_errors(driver: &str) -> (u32, Vec<String>, bool) {
    if driver.is_empty() || driver == "unknown" {
        return (0, Vec::new(), false);
    }
    let Some(out) = run_cmd_capture(
        "journalctl",
        &["-k", "-b", "-o", "cat", "--since", "-6 hours", "-n", "500"],
    ) else {
        return (0, Vec::new(), false);
    };

    let driver_lower = driver.to_lowercase();
    let keywords = [
        "microcode sw error",
        "firmware failed",
        "failed to start",
        "timed out",
        "timeout",
        "tx timeout",
        "disconnected",
        "beacon loss",
        "beacon missed",
        "no beacon heard",
        "hardware error",
        "rtl8xxxu: failed",
    ];
    let mut count = 0u32;
    let mut signatures: Vec<String> = Vec::new();
    for line in out.lines() {
        let lower = line.to_lowercase();
        if !lower.contains(&driver_lower) {
            continue;
        }
        if lower.contains("loaded firmware version") || lower.contains("firmware-version") {
            continue;
        }
        for keyword in keywords {
            if lower.contains(keyword) {
                count = count.saturating_add(1);
                let sig = keyword.to_string();
                if signatures.len() < 5 && !signatures.contains(&sig) {
                    signatures.push(sig);
                }
                break;
            }
        }
    }
    (count, signatures, true)
}

fn parse_iw_link(out: &str) -> ParsedLink {
    let mut parsed = ParsedLink::default();
    for raw in out.lines() {
        let line = raw.trim();
        if line.starts_with("Connected to ") {
            parsed.connected = true;
        } else if let Some(v) = line.strip_prefix("SSID: ") {
            parsed.ssid = Some(unescape_iw_ssid(v.trim()));
        } else if let Some(v) = line.strip_prefix("freq: ") {
            parsed.frequency_mhz = v
                .split_whitespace()
                .next()
                .and_then(|f| f.parse::<f64>().ok())
                .map(|f| f.round() as u32);
        } else if let Some(v) = line.strip_prefix("signal: ") {
            parsed.signal_dbm = v
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<i32>().ok());
        } else if let Some(v) = line.strip_prefix("tx bitrate: ") {
            parsed.tx_bitrate_mbps = parse_mbps(v);
        } else if let Some(v) = line.strip_prefix("rx bitrate: ") {
            parsed.rx_bitrate_mbps = parse_mbps(v);
        }
    }
    parsed
}

fn parse_station_dump(out: &str) -> Option<StationCounters> {
    let mut counters = StationCounters::default();
    let mut saw_station = false;
    for raw in out.lines() {
        let line = raw.trim();
        if line.starts_with("Station ") {
            saw_station = true;
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "tx packets" => counters.tx_packets = parse_u64(value),
            "tx retries" => counters.tx_retries = parse_u64(value),
            "tx failed" => counters.tx_failed = parse_u64(value),
            "beacon loss" => counters.beacon_loss = parse_u64(value),
            "signal avg" => counters.signal_avg_dbm = parse_i32(value),
            "connected time" => counters.connected_seconds = parse_u64(value),
            _ => {}
        }
    }
    if saw_station {
        Some(counters)
    } else {
        None
    }
}

fn parse_ethtool_i(out: &str) -> EthtoolInfo {
    let mut info = EthtoolInfo {
        driver: "unknown".to_string(),
        firmware_version: None,
    };
    for line in out.lines() {
        if let Some(v) = line.strip_prefix("driver: ") {
            info.driver = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("firmware-version: ") {
            let v = v.trim();
            if !v.is_empty() && v != "N/A" {
                info.firmware_version = Some(v.to_string());
            }
        }
    }
    info
}

fn parse_default_gateway(out: &str) -> Option<String> {
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        if parts.next()? != "default" {
            continue;
        }
        let mut previous = "";
        for part in parts {
            if previous == "via" {
                return Some(part.to_string());
            }
            previous = part;
        }
    }
    None
}

fn parse_ping(out: &str) -> Option<PingSummary> {
    let mut summary = PingSummary {
        transmitted: 0,
        received: 0,
        loss_pct: 0.0,
        avg_ms: None,
        min_ms: None,
        max_ms: None,
    };
    let mut saw_packets = false;

    for line in out.lines() {
        let line = line.trim();
        if line.contains("packets transmitted") && line.contains("packet loss") {
            saw_packets = true;
            let before_loss = line.split("packet loss").next().unwrap_or(line);
            // iputils may insert "+N errors" before the percentage, so read the
            // loss from the token that carries '%' instead of the third number.
            let loss = before_loss
                .split_whitespace()
                .find(|token| token.ends_with('%'))
                .and_then(|token| token.trim_end_matches('%').parse::<f64>().ok());
            let mut numbers = before_loss
                .split(|c: char| !c.is_ascii_digit())
                .filter(|s| !s.is_empty());
            let transmitted = numbers.next().and_then(|s| s.parse::<u32>().ok());
            let received = numbers.next().and_then(|s| s.parse::<u32>().ok());
            if let (Some(t), Some(r), Some(l)) = (transmitted, received, loss) {
                summary.transmitted = t;
                summary.received = r;
                summary.loss_pct = l;
            }
        } else if let Some(idx) = line.find("min/avg/max") {
            let metrics = &line[idx..];
            let Some(eq) = metrics.find('=') else {
                continue;
            };
            let values = metrics[eq + 1..].trim();
            let values = values.split(" ms").next().unwrap_or(values);
            let mut parts = values.split('/');
            summary.min_ms = parts.next().and_then(|s| s.trim().parse::<f64>().ok());
            summary.avg_ms = parts.next().and_then(|s| s.trim().parse::<f64>().ok());
            summary.max_ms = parts.next().and_then(|s| s.trim().parse::<f64>().ok());
        }
    }
    if saw_packets {
        Some(summary)
    } else {
        None
    }
}

fn counter_deltas(
    before: Option<StationCounters>,
    after: Option<StationCounters>,
) -> (Option<u64>, Option<u64>, Option<u64>, Option<u64>, Option<f64>) {
    let (Some(before), Some(after)) = (before, after) else {
        return (None, None, None, None, None);
    };
    let delta = |b: Option<u64>, a: Option<u64>| match (b, a) {
        (Some(b), Some(a)) => Some(a.saturating_sub(b)),
        _ => None,
    };
    let packets = delta(before.tx_packets, after.tx_packets);
    let retries = delta(before.tx_retries, after.tx_retries);
    let failed = delta(before.tx_failed, after.tx_failed);
    let beacons = delta(before.beacon_loss, after.beacon_loss);
    let ratio = ratio(retries, packets);
    (packets, retries, failed, beacons, ratio)
}

fn ratio(numerator: Option<u64>, denominator: Option<u64>) -> Option<f64> {
    match (numerator, denominator) {
        (Some(n), Some(d)) if d > 0 => Some((n as f64 / d as f64) * 100.0),
        _ => None,
    }
}

fn parse_mbps(value: &str) -> Option<f64> {
    value
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<f64>().ok())
}

fn parse_u64(value: &str) -> Option<u64> {
    value
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<u64>().ok())
}

fn parse_i32(value: &str) -> Option<i32> {
    value
        .split_whitespace()
        .next()
        .and_then(|v| v.parse::<i32>().ok())
}

fn band_from_frequency(mhz: u32) -> String {
    if mhz < 3000 {
        "2.4 GHz".to_string()
    } else if mhz < 5925 {
        "5 GHz".to_string()
    } else {
        "6 GHz".to_string()
    }
}

fn quality_from_signal(dbm: i32) -> u32 {
    // Rough display-only mapping; never used as proof of throughput.
    let quality = 2 * (dbm + 100);
    quality.clamp(0, 100) as u32
}

fn unescape_iw_ssid(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() && bytes[i + 1] == b'x' {
            if let Ok(byte) = u8::from_str_radix(&value[i + 2..i + 4], 16) {
                out.push(byte as char);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn score_link(
    connected: bool,
    signal_dbm: Option<i32>,
    band: Option<&str>,
    retry_ratio_pct: Option<f64>,
    ping: Option<&PingSummary>,
    beacon_loss_delta: Option<u64>,
    probe_seconds: f64,
    driver: &str,
    driver_error_count: u32,
) -> (u32, &'static str, String) {
    if !connected {
        return (
            0,
            "disconnected",
            format!(
                "The `{driver}` adapter is present but not associated with a network. Link quality cannot be scored until it connects."
            ),
        );
    }

    let mut score: i32 = 100;
    let mut issues: Vec<String> = Vec::new();

    if let Some(signal) = signal_dbm {
        if signal <= -78 {
            score -= 35;
            issues.push(format!("very weak signal ({signal} dBm)"));
        } else if signal <= -72 {
            score -= 22;
            issues.push(format!("weak signal ({signal} dBm)"));
        } else if signal <= -67 {
            score -= 10;
            issues.push(format!("moderate signal ({signal} dBm)"));
        }
    }

    if let Some(retry) = retry_ratio_pct {
        if retry >= 25.0 {
            score -= 25;
            issues.push(format!("high TX retry ratio ({retry:.1}%)"));
        } else if retry >= 12.0 {
            score -= 15;
            issues.push(format!("elevated TX retry ratio ({retry:.1}%)"));
        } else if retry >= 6.0 {
            score -= 7;
        }
    }

    if let Some(ping) = ping {
        if ping.loss_pct >= 10.0 {
            score -= 25;
            issues.push(format!("{:.0}% gateway packet loss", ping.loss_pct));
        } else if ping.loss_pct >= 3.0 {
            score -= 15;
            issues.push(format!("{:.0}% gateway packet loss", ping.loss_pct));
        } else if ping.loss_pct > 0.0 {
            score -= 5;
        }
        if let Some(avg) = ping.avg_ms {
            if avg >= 100.0 {
                score -= 15;
                issues.push(format!("{avg:.0} ms average gateway latency"));
            } else if avg >= 50.0 {
                score -= 8;
                issues.push(format!("{avg:.0} ms average gateway latency"));
            } else if avg >= 25.0 {
                score -= 3;
            }
        }
    }

    if probe_seconds > 0.0 {
        if let Some(loss) = beacon_loss_delta {
            let per_min = loss as f64 / probe_seconds.max(0.5) * 60.0;
            if per_min >= 2.0 {
                score -= 12;
                issues.push(format!("beacon loss ({per_min:.1}/min)"));
            } else if per_min >= 0.5 {
                score -= 6;
                issues.push(format!("beacon loss ({per_min:.1}/min)"));
            }
        }
    }

    if driver_error_count >= 5 {
        score -= 15;
        issues.push(format!(
            "{driver_error_count} matching kernel-log driver errors in the last 6 hours"
        ));
    } else if driver_error_count > 0 {
        score -= 5;
        issues.push(format!(
            "{driver_error_count} matching kernel-log driver error(s) in the last 6 hours"
        ));
    }

    let score = score.clamp(0, 100) as u32;
    let verdict = if score < 55 { "degraded" } else if score < 80 { "fair" } else { "healthy" };

    let band_text = band.unwrap_or("unknown band");
    let signal_text = signal_dbm
        .map(|s| format!("{s} dBm"))
        .unwrap_or_else(|| "signal unavailable".to_string());
    let ping_text = ping
        .and_then(|p| p.avg_ms.map(|avg| format!("{avg:.1} ms")))
        .map(|avg| format!(", gateway ping {avg}"))
        .unwrap_or_default();

    let summary = if issues.is_empty() {
        format!(
            "Link is associated on {band_text} at {signal_text}{ping_text}. Negotiated rates are not measured internet throughput."
        )
    } else {
        format!(
            "Link is associated on {band_text} at {signal_text}{ping_text}. Observed: {}. Weak signal remains an RF/antenna limitation, not a software fault.",
            issues.join("; ")
        )
    };

    (score, verdict, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IW_DEV: &str = "phy#1
\tInterface wlx08beac345be2
\t\tifindex 3
\t\twdev 0x100000001
\t\taddr 08:be:ac:34:5b:e2
\t\ttype managed
\t\tchannel 1 (2412 MHz), width: 20 MHz, center1: 2412 MHz
phy#0
\tUnnamed/non-netdev interface
\t\twdev 0x2
\t\taddr 30:24:32:7a:d1:d7
\t\ttype P2P-device
\tInterface wlp108s0
\t\tifindex 2
\t\twdev 0x1
\t\taddr 30:24:32:7a:d1:d6
\t\ttype managed
";

    const IW_LINK: &str = "Connected to ca:36:28:de:b9:1c (on wlx08beac345be2)
\tSSID: Not Your Father's Network\\x20
\tfreq: 2412.0
\tRX: 69747862 bytes (128027 packets)
\tTX: 148206355 bytes (137816 packets)
\tsignal: -36 dBm
\trx bitrate: 65.0 MBit/s MCS 7
\ttx bitrate: 72.2 MBit/s MCS 7 short GI
\tbss flags: short-preamble short-slot-time
\tdtim period: 2
\tbeacon int: 100
";

    const STATION: &str = "Station ca:36:28:de:b9:1c (on wlx08beac345be2)
\tauthorized:\tyes
\tauthenticated:\tyes
\tassociated:\tyes
\trx bytes:\t69747862
\trx packets:\t128027
\ttx bytes:\t148206355
\ttx packets:\t137816
\ttx retries:\t12
\ttx failed:\t1
\tbeacon loss:\t3
\t\tbeacon rx:\t18229
\trx drop misc:\t96
\tsignal:\t-36 dBm
\tsignal avg:\t-42 dBm
\ttx bitrate:\t72.2 MBit/s MCS 7 short GI
\trx bitrate:\t65.0 MBit/s MCS 7
\tconnected time:\t1948 seconds
";

    const ETHTOOL: &str = "driver: rtl8xxxu
version: 7.0.0-44-generic
firmware-version: N/A
expansion-rom-version:
bus-info: 1-1:1.2
";

    const PING: &str = "PING 10.50.95.223 (10.50.95.223) 56(84) bytes of data.
64 bytes from 10.50.95.223: icmp_seq=1 ttl=64 time=2.12 ms
64 bytes from 10.50.95.223: icmp_seq=2 ttl=64 time=2.01 ms

--- 10.50.95.223 ping statistics ---
4 packets transmitted, 3 received, +1 errors, 25% packet loss, time 805ms
rtt min/avg/max/mdev = 1.900/2.080/2.400/0.200 ms
";

    #[test]
    fn lists_only_managed_interfaces() {
        let ifaces = parse_iw_dev(IW_DEV);
        assert_eq!(ifaces, vec!["wlx08beac345be2", "wlp108s0"]);
    }

    #[test]
    fn parses_connected_link() {
        let link = parse_iw_link(IW_LINK);
        assert!(link.connected);
        assert_eq!(link.ssid.as_deref(), Some("Not Your Father's Network "));
        assert_eq!(link.frequency_mhz, Some(2412));
        assert_eq!(link.signal_dbm, Some(-36));
        assert_eq!(link.tx_bitrate_mbps, Some(72.2));
        assert_eq!(link.rx_bitrate_mbps, Some(65.0));
    }

    #[test]
    fn parses_station_counters() {
        let c = parse_station_dump(STATION).expect("station");
        assert_eq!(c.tx_packets, Some(137816));
        assert_eq!(c.tx_retries, Some(12));
        assert_eq!(c.tx_failed, Some(1));
        assert_eq!(c.beacon_loss, Some(3));
        assert_eq!(c.signal_avg_dbm, Some(-42));
        assert_eq!(c.connected_seconds, Some(1948));
    }

    #[test]
    fn parses_ethtool_driver_and_firmware() {
        let info = parse_ethtool_i(ETHTOOL);
        assert_eq!(info.driver, "rtl8xxxu");
        assert_eq!(info.firmware_version, None);
    }

    #[test]
    fn parses_ping_loss_and_latency() {
        let ping = parse_ping(PING).expect("ping");
        assert_eq!(ping.transmitted, 4);
        assert_eq!(ping.received, 3);
        assert_eq!(ping.loss_pct, 25.0);
        assert_eq!(ping.avg_ms, Some(2.08));
        assert_eq!(ping.min_ms, Some(1.9));
        assert_eq!(ping.max_ms, Some(2.4));
    }

    #[test]
    fn computes_counter_deltas_not_cumulative_values() {
        let before = StationCounters {
            tx_packets: Some(1000),
            tx_retries: Some(10),
            tx_failed: Some(1),
            beacon_loss: Some(2),
            ..Default::default()
        };
        let after = StationCounters {
            tx_packets: Some(1400),
            tx_retries: Some(18),
            tx_failed: Some(1),
            beacon_loss: Some(3),
            ..Default::default()
        };
        let (packets, retries, failed, beacons, ratio) =
            counter_deltas(Some(before), Some(after));
        assert_eq!(packets, Some(400));
        assert_eq!(retries, Some(8));
        assert_eq!(failed, Some(0));
        assert_eq!(beacons, Some(1));
        assert_eq!(ratio, Some(2.0));
    }

    #[test]
    fn weak_signal_alone_is_reported_honestly() {
        let (score, verdict, summary) = score_link(
            true,
            Some(-80),
            Some("2.4 GHz"),
            Some(1.0),
            None,
            None,
            0.0,
            "iwlwifi",
            0,
        );
        assert!(score < 80);
        assert_eq!(verdict, "fair");
        assert!(summary.contains("RF/antenna limitation"));
    }

    #[test]
    fn disconnected_is_not_scored_as_degraded() {
        let (score, verdict, summary) =
            score_link(false, None, None, None, None, None, 0.0, "iwlwifi", 0);
        assert_eq!(score, 0);
        assert_eq!(verdict, "disconnected");
        assert!(summary.contains("not associated"));
    }

    #[test]
    #[ignore]
    fn live_probe_persists_and_compares() {
        let store = kb_core::KnowledgeStore::open_at(
            &std::env::temp_dir().join("kernelbridge-wifi-probe-test.db"),
        )
        .expect("store");
        let report = probe_wifi_health(&store, true).expect("probe");
        assert!(
            [
                "insufficient_history",
                "not_comparable",
                "stable",
                "improved",
                "degraded",
                "mixed"
            ]
            .contains(&report.comparison.verdict.as_str())
        );
        assert_eq!(report.snapshot.connected, true);
        assert!(report.snapshot.health_score <= 100);
        let stored = store
            .latest_wifi_snapshot_for_kernel(&report.snapshot.kernel_release)
            .expect("lookup")
            .expect("stored snapshot");
        assert_eq!(stored.id, report.snapshot.id);
        println!("{}", serde_json::to_string_pretty(&report).expect("json"));
    }

    #[test]
    #[ignore]
    fn live_collect_wifi_link() {
        let sample = collect_wifi_link(true).expect("a Wi-Fi interface");
        println!("{}", serde_json::to_string_pretty(&sample).expect("json"));
    }

    #[test]
    fn maps_bands() {
        assert_eq!(band_from_frequency(2412), "2.4 GHz");
        assert_eq!(band_from_frequency(5180), "5 GHz");
        assert_eq!(band_from_frequency(6115), "6 GHz");
    }

}
