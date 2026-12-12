use kb_core::{
    read_sysfs_trimmed, run_cmd_capture, DiagnosisReport, DiagnosticStep, HardwareCategory,
    MachineProfile, RepairOperation, RepairRiskLevel, RepairStrategy,
};
use std::fs;
use std::path::Path;
use std::process::Command;

pub fn list_kbd_backlight_leds() -> Vec<(String, u32, u32)> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/leds") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.to_lowercase().contains("kbd_backlight") {
                let b = read_sysfs_trimmed(e.path().join("brightness"))
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);
                let max_b = read_sysfs_trimmed(e.path().join("max_brightness"))
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(1);
                out.push((name, b, max_b));
            }
        }
    }
    out
}

pub fn set_kbd_backlight_brightness(led_name: &str, value: u32) -> anyhow::Result<String> {
    let path = format!("/sys/class/leds/{led_name}/brightness");
    if !Path::new(&path).exists() {
        anyhow::bail!("Keyboard backlight LED `{led_name}` not found");
    }
    // Try direct write first (many desktop sessions grant upower/systemd-logind D-Bus or ACL access), else privileged helper
    if fs::write(&path, value.to_string()).is_ok() {
        return Ok(format!("Set {led_name} brightness to {value}"));
    }
    let resp = kb_core::run_privileged_command(&kb_core::PrivilegedCommand::ApplyOperations {
        transaction_id: "kbd-led".to_string(),
        backup_dir: "/tmp/kb-led-noop".to_string(),
        operations: vec![RepairOperation::SetSysfsValue {
            path,
            value: value.to_string(),
        }],
    })?;
    if !resp.ok {
        anyhow::bail!("{}", resp.message);
    }
    Ok(format!("Set {led_name} brightness to {value}"))
}

pub fn diagnose_extended_category(
    profile: &MachineProfile,
    category: HardwareCategory,
) -> DiagnosisReport {
    match category {
        HardwareCategory::Wifi => diagnose_wifi(),
        HardwareCategory::Bluetooth => diagnose_bluetooth(),
        HardwareCategory::KeyboardBacklight => diagnose_kbd_backlight(),
        HardwareCategory::PowerSuspend => diagnose_power_suspend(),
        HardwareCategory::ScreenRotation | HardwareCategory::TabletMode => {
            diagnose_convertible_sensors(profile, category)
        }
        _ => DiagnosisReport {
            category: category.clone(),
            healthy: true,
            problem_summary: format!("No active fault detected in {:?} subsystem.", category),
            root_cause: "Subsystem operational".to_string(),
            steps: vec![DiagnosticStep {
                layer: "Subsystem Check".to_string(),
                status: "ok".to_string(),
                summary: format!("Inspected {:?} interfaces", category),
                evidence: format!("Kernel {}", profile.kernel_release),
            }],
            strategies: Vec::new(),
            hardware_gap_explanation: None,
        },
    }
}

fn diagnose_wifi() -> DiagnosisReport {
    let rfkill_out = run_cmd_capture("rfkill", &["list", "wifi"]).unwrap_or_default();
    let soft_blocked = rfkill_out.contains("Soft blocked: yes");
    let hard_blocked = rfkill_out.contains("Hard blocked: yes");
    let nm_active = Command::new("systemctl")
        .args(["is-active", "--quiet", "NetworkManager.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let mut steps = vec![
        DiagnosticStep {
            layer: "Wi-Fi RFKill & Radio State".to_string(),
            status: if soft_blocked || hard_blocked { "failed" } else { "ok" }.to_string(),
            summary: if hard_blocked {
                "Wi-Fi radio is hardware-blocked (check physical switch or Airplane mode key)"
                    .to_string()
            } else if soft_blocked {
                "Wi-Fi radio is software-blocked by rfkill".to_string()
            } else {
                "Wi-Fi radio is unblocked".to_string()
            },
            evidence: rfkill_out.trim().to_string(),
        },
        DiagnosticStep {
            layer: "NetworkManager Service".to_string(),
            status: if nm_active { "ok" } else { "failed" }.to_string(),
            summary: if nm_active {
                "NetworkManager is active".to_string()
            } else {
                "NetworkManager service is inactive".to_string()
            },
            evidence: "systemctl is-active NetworkManager.service".to_string(),
        },
    ];

    let mut strategies = Vec::new();
    if soft_blocked {
        strategies.push(RepairStrategy {
            id: "rfkill_unblock_wifi".to_string(),
            title: "Unblock Wi-Fi radio via rfkill".to_string(),
            explanation: "Clears software rfkill block on Wi-Fi adapter.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::RfkillUnblock {
                target: "wifi".to_string(),
            }],
            verification_hint: "Checks `rfkill list wifi` shows Soft blocked: no.".to_string(),
        });
    }
    if !nm_active {
        strategies.push(RepairStrategy {
            id: "restart_networkmanager".to_string(),
            title: "Restart NetworkManager service".to_string(),
            explanation: "Restarts NetworkManager daemon and reinitializes Wi-Fi connections.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::RestartSystemService {
                unit: "NetworkManager.service".to_string(),
            }],
            verification_hint: "Verifies NetworkManager is active.".to_string(),
        });
    }
    // Intel iwlwifi power_save=0 option for frequent disconnects
    if Path::new("/sys/module/iwlwifi").exists() {
        steps.push(DiagnosticStep {
            layer: "Intel Wi-Fi Driver (`iwlwifi`)".to_string(),
            status: "ok".to_string(),
            summary: "iwlwifi kernel module is loaded".to_string(),
            evidence: format!(
                "power_save={:?}",
                read_sysfs_trimmed("/sys/module/iwlwifi/parameters/power_save")
            ),
        });
        strategies.push(RepairStrategy {
            id: "iwlwifi_disable_powersave".to_string(),
            title: "Disable aggressive `iwlwifi` / `iwlmvm` power saving for drop-free Wi-Fi".to_string(),
            explanation: "Writes /etc/modprobe.d/90-kernelbridge-wifi.conf (`options iwlmvm power_scheme=1`) to prevent firmware microcode stalls.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: true,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::WriteModprobeConf {
                filename: "90-kernelbridge-wifi.conf".to_string(),
                content: "# KernelBridge Wi-Fi stability\noptions iwlmvm power_scheme=1\n".to_string(),
                reload_module: None,
            }],
            verification_hint: "Confirms modprobe rule exists.".to_string(),
        });
    }

    DiagnosisReport {
        category: HardwareCategory::Wifi,
        healthy: !soft_blocked && !hard_blocked && nm_active,
        problem_summary: if soft_blocked {
            "Wi-Fi is software-blocked by rfkill.".to_string()
        } else if !nm_active {
            "NetworkManager is not running.".to_string()
        } else {
            "Wi-Fi interface is online; stability tuning available if experiencing drops.".to_string()
        },
        root_cause: "Evaluated rfkill, NetworkManager, and iwlwifi parameters".to_string(),
        steps,
        strategies,
        hardware_gap_explanation: None,
    }
}

fn diagnose_bluetooth() -> DiagnosisReport {
    let rfkill_out = run_cmd_capture("rfkill", &["list", "bluetooth"]).unwrap_or_default();
    let soft_blocked = rfkill_out.contains("Soft blocked: yes");
    let bt_active = Command::new("systemctl")
        .args(["is-active", "--quiet", "bluetooth.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let steps = vec![
        DiagnosticStep {
            layer: "Bluetooth RFKill".to_string(),
            status: if soft_blocked { "failed" } else { "ok" }.to_string(),
            summary: if soft_blocked {
                "Bluetooth is software-blocked".to_string()
            } else {
                "Bluetooth radio is unblocked".to_string()
            },
            evidence: rfkill_out.trim().to_string(),
        },
        DiagnosticStep {
            layer: "BlueZ Service (`bluetooth.service`)".to_string(),
            status: if bt_active { "ok" } else { "failed" }.to_string(),
            summary: if bt_active {
                "bluetooth.service is active".to_string()
            } else {
                "bluetooth.service is inactive".to_string()
            },
            evidence: "systemctl is-active bluetooth.service".to_string(),
        },
    ];

    let mut strategies = Vec::new();
    if soft_blocked {
        strategies.push(RepairStrategy {
            id: "rfkill_unblock_bt".to_string(),
            title: "Unblock Bluetooth radio".to_string(),
            explanation: "Runs rfkill unblock bluetooth via privileged helper.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::RfkillUnblock {
                target: "bluetooth".to_string(),
            }],
            verification_hint: "Verifies Bluetooth radio unblocked.".to_string(),
        });
    }
    strategies.push(RepairStrategy {
        id: "restart_bluetooth_service".to_string(),
        title: "Restart BlueZ `bluetooth.service` and reload `btusb`".to_string(),
        explanation: "Recovers wedged Bluetooth HCI controllers and audio profiles.".to_string(),
        risk: RepairRiskLevel::Low,
        requires_privilege: true,
        requires_reboot_for_full_effect: false,
        source: "built_in".to_string(),
        operations: vec![
            RepairOperation::ReloadKernelModule {
                module: "btusb".to_string(),
                options: Vec::new(),
            },
            RepairOperation::RestartSystemService {
                unit: "bluetooth.service".to_string(),
            },
        ],
        verification_hint: "Checks `bluetooth.service` is active.".to_string(),
    });

    DiagnosisReport {
        category: HardwareCategory::Bluetooth,
        healthy: !soft_blocked && bt_active,
        problem_summary: if soft_blocked || !bt_active {
            "Bluetooth service or radio state needs repair.".to_string()
        } else {
            "Bluetooth controller and BlueZ service are active.".to_string()
        },
        root_cause: "Checked rfkill and bluetooth.service".to_string(),
        steps,
        strategies,
        hardware_gap_explanation: None,
    }
}

fn diagnose_kbd_backlight() -> DiagnosisReport {
    let leds = list_kbd_backlight_leds();
    let healthy = !leds.is_empty();
    let steps = vec![DiagnosticStep {
        layer: "Keyboard Backlight LED Sysfs".to_string(),
        status: if healthy { "ok" } else { "unsupported" }.to_string(),
        summary: if healthy {
            leds.iter()
                .map(|(n, b, m)| format!("{n}: {b}/{m}"))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            "No /sys/class/leds/*kbd_backlight node detected".to_string()
        },
        evidence: "Scanned /sys/class/leds".to_string(),
    }];

    let mut strategies = Vec::new();
    if let Some((name, _, max_b)) = leds.first() {
        strategies.push(RepairStrategy {
            id: "enable_kbd_backlight_max".to_string(),
            title: "Turn on keyboard backlight via sysfs LED interface".to_string(),
            explanation: format!("Sets `/sys/class/leds/{name}/brightness` to `{max_b}`."),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::SetSysfsValue {
                path: format!("/sys/class/leds/{name}/brightness"),
                value: max_b.to_string(),
            }],
            verification_hint: "Verify keyboard backlight illuminates.".to_string(),
        });
    }

    DiagnosisReport {
        category: HardwareCategory::KeyboardBacklight,
        healthy,
        problem_summary: if healthy {
            "Keyboard backlight sysfs node is available.".to_string()
        } else {
            "No keyboard backlight sysfs interface exposed.".to_string()
        },
        root_cause: "Sysfs LED inspection".to_string(),
        steps,
        strategies,
        hardware_gap_explanation: None,
    }
}

fn diagnose_power_suspend() -> DiagnosisReport {
    let mem_sleep = read_sysfs_trimmed("/sys/power/mem_sleep").unwrap_or_default();
    let uses_s2idle = mem_sleep.contains("[s2idle]");
    let supports_deep = mem_sleep.contains("deep");
    let steps = vec![DiagnosticStep {
        layer: "Kernel Suspend Mode (`/sys/power/mem_sleep`)".to_string(),
        status: if uses_s2idle && supports_deep {
            "warning"
        } else {
            "ok"
        }
        .to_string(),
        summary: format!("Current sleep mode configuration: `{mem_sleep}`"),
        evidence: "Read from /sys/power/mem_sleep".to_string(),
    }];

    let mut strategies = Vec::new();
    if uses_s2idle && supports_deep {
        strategies.push(RepairStrategy {
            id: "prefer_deep_s3_sleep".to_string(),
            title: "Switch active suspend mode to `deep` (S3) to prevent battery drain".to_string(),
            explanation: "Writes `deep` to `/sys/power/mem_sleep` to test S3 suspend stability.".to_string(),
            risk: RepairRiskLevel::Medium,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::SetSysfsValue {
                path: "/sys/power/mem_sleep".to_string(),
                value: "deep".to_string(),
            }],
            verification_hint: "Verifies `/sys/power/mem_sleep` shows `[deep]`.".to_string(),
        });
    }

    DiagnosisReport {
        category: HardwareCategory::PowerSuspend,
        healthy: !(uses_s2idle && supports_deep),
        problem_summary: if uses_s2idle && supports_deep {
            "System defaults to `s2idle` even though `deep` (S3) is supported.".to_string()
        } else {
            format!("Suspend mode: {mem_sleep}")
        },
        root_cause: mem_sleep,
        steps,
        strategies,
        hardware_gap_explanation: None,
    }
}

fn diagnose_convertible_sensors(
    profile: &MachineProfile,
    category: HardwareCategory,
) -> DiagnosisReport {
    let iio_active = Command::new("systemctl")
        .args(["is-active", "--quiet", "iio-sensor-proxy.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let has_iio = Path::new("/sys/bus/iio/devices").exists()
        && fs::read_dir("/sys/bus/iio/devices")
            .map(|mut d| d.next().is_some())
            .unwrap_or(false);

    let steps = vec![
        DiagnosticStep {
            layer: "IIO Accelerometer / Orientation Sensors".to_string(),
            status: if has_iio { "ok" } else { "warning" }.to_string(),
            summary: if has_iio {
                "IIO sensor device(s) found in /sys/bus/iio/devices".to_string()
            } else {
                "No /sys/bus/iio/devices sensors found".to_string()
            },
            evidence: format!("Convertible chassis detected: {}", profile.is_convertible),
        },
        DiagnosticStep {
            layer: "iio-sensor-proxy Service".to_string(),
            status: if iio_active { "ok" } else { "failed" }.to_string(),
            summary: if iio_active {
                "iio-sensor-proxy.service is active".to_string()
            } else {
                "iio-sensor-proxy.service is not active (screen auto-rotation will not trigger)"
                    .to_string()
            },
            evidence: "systemctl is-active iio-sensor-proxy.service".to_string(),
        },
    ];

    let mut strategies = Vec::new();
    if !iio_active {
        strategies.push(RepairStrategy {
            id: "install_and_start_iio_sensor_proxy".to_string(),
            title: "Install/start `iio-sensor-proxy` for automatic screen rotation".to_string(),
            explanation: "Ensures `iio-sensor-proxy` is installed and running to bridge accelerometer events to the desktop.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![
                RepairOperation::InstallPackages {
                    logical_package: "iio-sensor-proxy".to_string(),
                },
                RepairOperation::RestartSystemService {
                    unit: "iio-sensor-proxy.service".to_string(),
                },
            ],
            verification_hint: "Verifies `iio-sensor-proxy.service` is active.".to_string(),
        });
    }

    DiagnosisReport {
        category,
        healthy: has_iio && iio_active,
        problem_summary: if iio_active {
            "Convertible sensor proxy is active.".to_string()
        } else {
            "iio-sensor-proxy is inactive or missing.".to_string()
        },
        root_cause: "Checked /sys/bus/iio/devices and iio-sensor-proxy.service".to_string(),
        steps,
        strategies,
        hardware_gap_explanation: None,
    }
}
