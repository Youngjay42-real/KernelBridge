use kb_core::{
    read_sysfs_trimmed, run_privileged_command, DiagnosisReport, DiagnosticStep, HardwareCategory,
    MachineProfile, PrivilegedCommand, RepairOperation, RepairRiskLevel, RepairStrategy,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyScreenStatus {
    pub supported_by_drm: bool,
    pub connector_name: Option<String>,
    pub sw_state: Option<String>,
    pub hw_state: Option<String>,
    pub wmi_driver_loaded: bool,
    pub explanation: String,
}

pub fn get_privacy_screen_state() -> PrivacyScreenStatus {
    let wmi_loaded = fs::read_to_string("/proc/modules")
        .map(|m| m.lines().any(|l| l.starts_with("hp_wmi ") || l.starts_with("thinkpad_acpi ")))
        .unwrap_or(false);

    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let p = entry.path();
            let sw_path = p.join("privacy_screen_sw_state");
            let hw_path = p.join("privacy_screen_hw_state");
            if sw_path.exists() || hw_path.exists() {
                let conn = entry.file_name().to_string_lossy().to_string();
                let sw_state = read_sysfs_trimmed(&sw_path);
                let hw_state = read_sysfs_trimmed(&hw_path);
                return PrivacyScreenStatus {
                    supported_by_drm: true,
                    connector_name: Some(conn.clone()),
                    sw_state,
                    hw_state,
                    wmi_driver_loaded: wmi_loaded,
                    explanation: format!(
                        "DRM connector `{conn}` exposes hardware privacy screen sysfs interface."
                    ),
                };
            }
        }
    }

    PrivacyScreenStatus {
        supported_by_drm: false,
        connector_name: None,
        sw_state: None,
        hw_state: None,
        wmi_driver_loaded: wmi_loaded,
        explanation: "No DRM `privacy_screen_sw_state` or `privacy_screen_hw_state` interface is exposed by the active kernel/display driver.".to_string(),
    }
}

pub fn set_privacy_screen_state(enabled: bool) -> anyhow::Result<PrivacyScreenStatus> {
    let status = get_privacy_screen_state();
    let Some(conn) = status.connector_name else {
        anyhow::bail!(
            "Cannot toggle hardware privacy screen: no DRM privacy_screen_sw_state interface exists. KernelBridge never substitutes ordinary screen dimming for real hardware privacy panels."
        );
    };
    let sysfs_path = format!("/sys/class/drm/{conn}/privacy_screen_sw_state");
    let target_val = if enabled { "1" } else { "0" };
    if fs::write(&sysfs_path, target_val).is_err() {
        let resp = run_privileged_command(&PrivilegedCommand::ApplyOperations {
            transaction_id: format!("privacy-{}", chrono_stub()),
            backup_dir: "/tmp/kb-privacy-noop".to_string(),
            operations: vec![RepairOperation::SetSysfsValue {
                path: sysfs_path,
                value: target_val.to_string(),
            }],
        })?;
        if !resp.ok {
            anyhow::bail!("{}", resp.message);
        }
    }
    Ok(get_privacy_screen_state())
}

fn chrono_stub() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn diagnose_privacy_screen(profile: &MachineProfile) -> DiagnosisReport {
    let st = get_privacy_screen_state();
    let mut steps = Vec::new();
    let mut strategies = Vec::new();

    steps.push(DiagnosticStep {
        layer: "DRM Privacy Screen Sysfs".to_string(),
        status: if st.supported_by_drm { "ok" } else { "unsupported" }.to_string(),
        summary: if st.supported_by_drm {
            format!(
                "Connector {:?} exposes hardware privacy screen (sw={:?}, hw={:?})",
                st.connector_name, st.sw_state, st.hw_state
            )
        } else {
            "Kernel DRM connector does not expose `privacy_screen_sw_state`".to_string()
        },
        evidence: st.explanation.clone(),
    });

    let hp_wmi_loaded = st.wmi_driver_loaded;
    steps.push(DiagnosticStep {
        layer: "Platform WMI / ACPI Privacy Interface".to_string(),
        status: if hp_wmi_loaded { "ok" } else { "warning" }.to_string(),
        summary: if hp_wmi_loaded {
            "Platform WMI driver is loaded".to_string()
        } else {
            "Platform WMI driver (hp_wmi / thinkpad_acpi) is not loaded".to_string()
        },
        evidence: format!("Machine: {} {}", profile.manufacturer, profile.model),
    });

    if !hp_wmi_loaded && profile.manufacturer.to_lowercase().contains("hp") {
        strategies.push(RepairStrategy {
            id: "load_hp_wmi_for_privacy".to_string(),
            title: "Load `hp_wmi` platform driver".to_string(),
            explanation: "Loads the HP WMI kernel module to expose HP hotkeys and WMI hardware interfaces.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::ReloadKernelModule {
                module: "hp_wmi".to_string(),
                options: Vec::new(),
            }],
            verification_hint: "Re-checks /sys/class/drm/*/privacy_screen* and HP WMI input events.".to_string(),
        });
    }

    let gap = if !st.supported_by_drm {
        Some(format!(
            "Hardware privacy-screen control is not exposed by Linux DRM on `{} {}` (kernel {}). This model needs a matching panel/platform kernel driver; KernelBridge will not fake the capability with ordinary backlight dimming.",
            profile.manufacturer, profile.model, profile.kernel_release
        ))
    } else if !Path::new("/sys/class/drm").exists() {
        Some("DRM sysfs directory unavailable.".to_string())
    } else {
        None
    };

    DiagnosisReport {
        category: HardwareCategory::PrivacyScreen,
        healthy: st.supported_by_drm,
        problem_summary: if st.supported_by_drm {
            "Hardware privacy screen interface is active and controllable.".to_string()
        } else {
            "No kernel DRM privacy-screen interface is currently exposed for this panel.".to_string()
        },
        root_cause: st.explanation,
        steps,
        strategies,
        hardware_gap_explanation: gap,
    }
}
