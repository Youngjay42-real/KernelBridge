use crate::db::{KernelSnapshot, KnowledgeStore, WifiHealthSnapshot};
use crate::system::{read_sysfs_trimmed, MachineProfile};
use crate::wifi::compare_wifi_health;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledKernel {
    pub release: String,
    pub is_current: bool,
    pub has_vmlinuz: bool,
    pub has_modules_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegressionFixPath {
    pub title: String,
    pub description: String,
    pub kind: String, // "modprobe_workaround" | "distro_kernel_update" | "boot_previous_kernel"
    pub requires_explicit_authorization: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelRegressionFinding {
    pub affected_area: String,
    pub current_kernel: String,
    pub previous_working_kernel: Option<String>,
    pub evidence: String,
    pub fix_paths: Vec<RegressionFixPath>,
}

pub fn list_installed_kernels(current: &str) -> Vec<InstalledKernel> {
    let mut releases = BTreeSet::new();
    if let Ok(entries) = fs::read_dir("/lib/modules") {
        for e in entries.flatten() {
            if e.path().is_dir() {
                releases.insert(e.file_name().to_string_lossy().to_string());
            }
        }
    }
    if let Ok(entries) = fs::read_dir("/boot") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(rel) = name.strip_prefix("vmlinuz-") {
                releases.insert(rel.to_string());
            }
        }
    }
    releases
        .into_iter()
        .map(|rel| InstalledKernel {
            is_current: rel == current,
            has_vmlinuz: std::path::Path::new(&format!("/boot/vmlinuz-{rel}")).exists(),
            has_modules_dir: std::path::Path::new(&format!("/lib/modules/{rel}")).exists(),
            release: rel,
        })
        .collect()
}

pub fn capture_current_snapshot(
    store: &KnowledgeStore,
    profile: &MachineProfile,
    working_categories: Vec<String>,
) -> anyhow::Result<KernelSnapshot> {
    let loaded_modules = read_loaded_relevant_modules();
    let input_names = read_input_device_names();
    let snap = KernelSnapshot {
        id: Uuid::new_v4().to_string(),
        kernel_release: profile.kernel_release.clone(),
        timestamp: Utc::now().to_rfc3339(),
        modules_json: serde_json::to_string(&loaded_modules)?,
        audio_codecs_json: serde_json::to_string(&profile.detected_capabilities.audio_codecs)?,
        input_devices_json: serde_json::to_string(&input_names)?,
        working_categories_json: serde_json::to_string(&working_categories)?,
    };
    store.save_kernel_snapshot(&snap)?;
    Ok(snap)
}

pub fn detect_kernel_regressions(
    store: &KnowledgeStore,
    profile: &MachineProfile,
) -> Vec<KernelRegressionFinding> {
    let mut findings = Vec::new();
    let installed = list_installed_kernels(&profile.kernel_release);
    let older_kernels: Vec<_> = installed.iter().filter(|k| !k.is_current && k.has_vmlinuz).collect();

    let snapshots = store.list_kernel_snapshots().unwrap_or_default();
    let current_modules = read_loaded_relevant_modules();
    let current_inputs = read_input_device_names();

    // Check against earlier kernel snapshots recorded by KernelBridge
    if let Some(prev) = snapshots
        .iter()
        .find(|s| s.kernel_release != profile.kernel_release)
    {
        let prev_inputs: Vec<String> =
            serde_json::from_str(&prev.input_devices_json).unwrap_or_default();
        let missing_inputs: Vec<String> = prev_inputs
            .into_iter()
            .filter(|name| !current_inputs.contains(name))
            .collect();
        if !missing_inputs.is_empty() {
            findings.push(KernelRegressionFinding {
                affected_area: "Input / Hotkey Devices".to_string(),
                current_kernel: profile.kernel_release.clone(),
                previous_working_kernel: Some(prev.kernel_release.clone()),
                evidence: format!(
                    "Input device(s) present under kernel {} are absent on {}: {}",
                    prev.kernel_release,
                    profile.kernel_release,
                    missing_inputs.join(", ")
                ),
                fix_paths: vec![
                    RegressionFixPath {
                        title: "Apply verified platform module parameters".to_string(),
                        description: "Check intel_hid / intel_vbtn / hp_wmi probe parameters and reload driver.".to_string(),
                        kind: "modprobe_workaround".to_string(),
                        requires_explicit_authorization: false,
                    },
                    RegressionFixPath {
                        title: format!("Boot previously installed kernel {} for verification", prev.kernel_release),
                        description: "Kernel and bootloader changes are never applied automatically; choose from GRUB/systemd-boot at reboot if workarounds fail.".to_string(),
                        kind: "boot_previous_kernel".to_string(),
                        requires_explicit_authorization: true,
                    },
                ],
            });
        }
    }

    // Real-time module parameter regression checks (e.g. intel_hid enable_5_button_array on 2-in-1s on newer kernels)
    if profile.is_convertible
        && current_modules.iter().any(|m| m == "intel_hid")
        && read_sysfs_trimmed("/sys/module/intel_hid/parameters/enable_5_button_array")
            .as_deref()
            == Some("N")
    {
        let prev_k = older_kernels.last().map(|k| k.release.clone());
        findings.push(KernelRegressionFinding {
            affected_area: "Convertible 5-Button Array / Side Volume Buttons".to_string(),
            current_kernel: profile.kernel_release.clone(),
            previous_working_kernel: prev_k,
            evidence: "intel_hid is loaded with enable_5_button_array=N on a convertible chassis, which suppresses ACPI INT33D5 5-button array events on kernels that do not quirk this DMI model.".to_string(),
            fix_paths: vec![
                RegressionFixPath {
                    title: "Enable intel_hid.enable_5_button_array=1".to_string(),
                    description: "Applies a persistent /etc/modprobe.d configuration and reloads intel_hid without changing your kernel.".to_string(),
                    kind: "modprobe_workaround".to_string(),
                    requires_explicit_authorization: false,
                },
            ],
        });
    }

    // Wi-Fi link health across kernel versions. Only findings backed by two
    // probes on the same driver are surfaced; RF conditions vary, so the
    // wording asks for an A/B boot test rather than claiming proof.
    if let Ok(Some(current_wifi)) =
        store.latest_wifi_snapshot_for_kernel(&profile.kernel_release)
    {
        if let Ok(Some(baseline_wifi)) = store.latest_wifi_snapshot_other_kernel(
            &profile.kernel_release,
            Some(current_wifi.driver.as_str()),
        ) {
            if let Some(finding) = wifi_regression_finding(&current_wifi, &baseline_wifi) {
                findings.push(finding);
            }
        }
    }

    findings
}

fn wifi_regression_finding(
    current: &WifiHealthSnapshot,
    baseline: &WifiHealthSnapshot,
) -> Option<KernelRegressionFinding> {
    let comparison = compare_wifi_health(current, Some(baseline));
    if comparison.verdict != "degraded" {
        return None;
    }

    Some(KernelRegressionFinding {
        affected_area: "Wi-Fi Link Quality".to_string(),
        current_kernel: current.kernel_release.clone(),
        previous_working_kernel: Some(baseline.kernel_release.clone()),
        evidence: comparison.summary,
        fix_paths: vec![
            RegressionFixPath {
                title: "Apply a verified Wi-Fi driver workaround".to_string(),
                description: format!(
                    "For `{}`, KernelBridge can disable aggressive power saving (and, only as a last resort, 802.11n) with a backed-up /etc/modprobe.d rule and verify the link after reload. Signal-strength shortfalls remain an RF/antenna limitation.",
                    current.driver
                ),
                kind: "modprobe_workaround".to_string(),
                requires_explicit_authorization: false,
            },
            RegressionFixPath {
                title: format!(
                    "Boot previously installed kernel {} for an A/B test",
                    baseline.kernel_release
                ),
                description: "Kernel and bootloader changes are never applied automatically; keep the older kernel installed and select it at reboot to confirm the regression before filing a driver bug.".to_string(),
                kind: "boot_previous_kernel".to_string(),
                requires_explicit_authorization: true,
            },
        ],
    })
}

fn read_loaded_relevant_modules() -> Vec<String> {
    let Ok(proc_modules) = fs::read_to_string("/proc/modules") else {
        return Vec::new();
    };
    let interesting = [
        "intel_hid",
        "intel_vbtn",
        "hp_wmi",
        "thinkpad_acpi",
        "asus_wmi",
        "dell_wmi",
        "snd_hda_intel",
        "snd_hda_codec_conexant",
        "snd_sof_pci_intel_skl",
        "uvcvideo",
        "iwlwifi",
        "btusb",
    ];
    proc_modules
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|m| interesting.contains(m))
        .map(|s| s.to_string())
        .collect()
}

fn read_input_device_names() -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/input") {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("event") {
                if let Some(name) = read_sysfs_trimmed(e.path().join("device/name")) {
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wifi_snapshot(
        kernel: &str,
        driver: &str,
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
            connected: true,
            band: Some("2.4 GHz".to_string()),
            frequency_mhz: Some(2412),
            signal_dbm: Some(signal),
            noise_dbm: Some(-95),
            link_quality_pct: Some(80),
            tx_bitrate_mbps: Some(72.2),
            rx_bitrate_mbps: Some(65.0),
            expected_throughput_mbps: Some(35.0),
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
    fn degraded_wifi_becomes_a_regression_finding() {
        let baseline = wifi_snapshot("7.0.0-43", "iwlwifi", -48, 2.0, 3.0, 0.0, 0);
        let current = wifi_snapshot("7.0.0-44", "iwlwifi", -60, 19.0, 55.0, 9.0, 4);
        let finding = wifi_regression_finding(&current, &baseline).expect("finding");
        assert_eq!(finding.affected_area, "Wi-Fi Link Quality");
        assert_eq!(finding.previous_working_kernel.as_deref(), Some("7.0.0-43"));
        assert!(finding.evidence.contains("7.0.0-43"));
        assert_eq!(finding.fix_paths.len(), 2);
    }

    #[test]
    fn stable_wifi_is_not_a_regression() {
        let baseline = wifi_snapshot("7.0.0-43", "iwlwifi", -48, 2.0, 3.0, 0.0, 0);
        let current = wifi_snapshot("7.0.0-44", "iwlwifi", -50, 3.0, 5.0, 0.0, 0);
        assert!(wifi_regression_finding(&current, &baseline).is_none());
    }

    #[test]
    fn driver_switch_is_not_a_wifi_regression() {
        let baseline = wifi_snapshot("7.0.0-43", "iwlwifi", -48, 2.0, 3.0, 0.0, 0);
        let current = wifi_snapshot("7.0.0-44", "rtl8xxxu", -70, 25.0, 80.0, 12.0, 9);
        assert!(wifi_regression_finding(&current, &baseline).is_none());
    }
}
