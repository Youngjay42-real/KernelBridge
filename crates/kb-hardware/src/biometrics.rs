use kb_core::{
    read_sysfs_trimmed, run_cmd_capture, DiagnosisReport, DiagnosticStep, HardwareCategory,
    MachineProfile, RepairOperation, RepairRiskLevel, RepairStrategy,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiometricDeviceDetail {
    pub kind: String, // "fingerprint" | "camera"
    pub identifier: String,
    pub label: String,
    pub driver_status: String,
    pub is_ir_capable: bool,
}

pub fn diagnose_fingerprint(profile: &MachineProfile) -> DiagnosisReport {
    let usb_ids = &profile.detected_capabilities.fingerprint_usb_ids;
    let fprintd_installed = Path::new("/usr/bin/fprintd-list").exists();
    let fprintd_service_ok = Command::new("systemctl")
        .args(["is-active", "--quiet", "fprintd.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let fprintd_devices_out = run_cmd_capture("fprintd-list", &[&whoami()]).unwrap_or_default();
    let fprintd_sees_reader = !fprintd_devices_out.is_empty()
        && !fprintd_devices_out.contains("No devices available");

    let mut steps = Vec::new();
    let mut strategies = Vec::new();

    steps.push(DiagnosticStep {
        layer: "USB / Biometric Hardware Enumeration".to_string(),
        status: if usb_ids.is_empty() { "warning" } else { "ok" }.to_string(),
        summary: if usb_ids.is_empty() {
            "No USB fingerprint sensor detected on USB bus".to_string()
        } else {
            format!("Detected fingerprint hardware ID(s): {}", usb_ids.join(", "))
        },
        evidence: "Enumerated from /sys/bus/usb/devices/{idVendor,idProduct}".to_string(),
    });

    steps.push(DiagnosticStep {
        layer: "fprintd & libfprint Service".to_string(),
        status: if fprintd_sees_reader {
            "ok"
        } else if fprintd_installed {
            "warning"
        } else {
            "failed"
        }
        .to_string(),
        summary: if fprintd_sees_reader {
            "fprintd recognizes the fingerprint reader".to_string()
        } else if fprintd_installed {
            format!(
                "fprintd is installed (active={fprintd_service_ok}), but reports no recognized reader"
            )
        } else {
            "fprintd / PAM fingerprint stack is not installed".to_string()
        },
        evidence: if fprintd_devices_out.is_empty() {
            "fprintd-list unavailable or returned empty".to_string()
        } else {
            fprintd_devices_out.trim().to_string()
        },
    });

    // Check specific Validity Sensors 138a:00ab (HP EliteBook x360 1030 G3) / 138a:0090 / 138a:0097
    let is_validity_moh = usb_ids
        .iter()
        .any(|id| matches!(id.as_str(), "138a:00ab" | "138a:0090" | "138a:0097" | "138a:009d"));
    let python_validity_present = Path::new("/usr/lib/python-validity").exists()
        || Path::new("/usr/share/python-validity").exists()
        || Command::new("systemctl")
            .args(["is-enabled", "--quiet", "python3-validity.service"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);

    if is_validity_moh {
        steps.push(DiagnosticStep {
            layer: "Validity Sensor Compatibility (`138a:00ab` / `009x`)".to_string(),
            status: if python_validity_present { "ok" } else { "failed" }.to_string(),
            summary: if python_validity_present {
                "open-fprintd / python-validity driver detected".to_string()
            } else {
                "Upstream libfprint does NOT support Validity 138a:00ab natively; requires open-fprintd + python-validity (community reverse-engineered driver) with TLS sensor pairing".to_string()
            },
            evidence: "Matched USB ID against libfprint unsupported/TOD compatibility table".to_string(),
        });
    }

    if !fprintd_installed && !is_validity_moh {
        strategies.push(RepairStrategy {
            id: "install_fprintd_stack".to_string(),
            title: "Install fprintd and PAM fingerprint authentication".to_string(),
            explanation: "Installs fprintd and distribution PAM integration while preserving password fallback.".to_string(),
            risk: RepairRiskLevel::SensitiveAuthOrKernel,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::InstallPackages {
                logical_package: "fprintd".to_string(),
            }],
            verification_hint: "Checks `fprintd-list` recognizes your sensor.".to_string(),
        });
    } else if fprintd_installed && !fprintd_service_ok {
        strategies.push(RepairStrategy {
            id: "restart_fprintd_service".to_string(),
            title: "Start and enable `fprintd.service`".to_string(),
            explanation: "Starts the D-Bus biometric daemon so enrollment and PAM verification can communicate with the reader.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::RestartSystemService {
                unit: "fprintd.service".to_string(),
            }],
            verification_hint: "Checks `fprintd.service` status and `fprintd-list`.".to_string(),
        });
    }

    let hardware_gap_explanation = if is_validity_moh && !python_validity_present {
        Some("Your Validity Sensors fingerprint reader (`138a:00ab`) uses an encrypted match-on-host protocol that is NOT supported by mainline `libfprint` / `fprintd` alone. Installing `fprintd` by itself will NOT make it work. It requires `open-fprintd` + `python-validity` (which replaces `fprintd` and initializes sensor firmware/pairing). All biometric templates stay strictly local.".to_string())
    } else if usb_ids.is_empty() {
        Some("No USB fingerprint sensor was found. If built-in via SPI/I2C, check ACPI/BIOS enablement.".to_string())
    } else {
        None
    };

    DiagnosisReport {
        category: HardwareCategory::Fingerprint,
        healthy: fprintd_sees_reader,
        problem_summary: if fprintd_sees_reader {
            "Fingerprint reader is active and ready for enrollment.".to_string()
        } else if is_validity_moh {
            "Validity 138a:00ab detected — requires open-fprintd / python-validity driver integration.".to_string()
        } else {
            "Fingerprint reader is not currently usable via fprintd.".to_string()
        },
        root_cause: steps
            .iter()
            .find(|s| s.status != "ok")
            .map(|s| s.summary.clone())
            .unwrap_or_else(|| "Fingerprint stack ready".to_string()),
        steps,
        strategies,
        hardware_gap_explanation,
    }
}

pub fn run_fprintd_enroll_step(finger: &str) -> anyhow::Result<String> {
    let allowed = [
        "right-index-finger",
        "right-middle-finger",
        "left-index-finger",
        "left-middle-finger",
    ];
    let target = if allowed.contains(&finger) {
        finger
    } else {
        "right-index-finger"
    };
    let out = Command::new("fprintd-enroll")
        .args(["-f", target])
        .output()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        anyhow::bail!("{}", combined.trim());
    }
    Ok(combined.trim().to_string())
}

pub fn run_fprintd_verify() -> anyhow::Result<String> {
    let out = Command::new("fprintd-verify").output()?;
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if !out.status.success() {
        anyhow::bail!("{}", combined.trim());
    }
    Ok(combined.trim().to_string())
}

pub fn diagnose_facial_recognition(_profile: &MachineProfile) -> DiagnosisReport {
    let mut cameras = Vec::new();
    let mut ir_nodes = Vec::new();

    if let Ok(entries) = fs::read_dir("/sys/class/video4linux") {
        for e in entries.flatten() {
            let node = e.file_name().to_string_lossy().to_string();
            let dev_path = format!("/dev/{node}");
            let name = read_sysfs_trimmed(e.path().join("name")).unwrap_or_else(|| node.clone());
            let fmt_out = run_cmd_capture("v4l2-ctl", &["-d", &dev_path, "--list-formats"])
                .unwrap_or_default();
            let is_ir = fmt_out.contains("GREY")
                || fmt_out.contains("Y16")
                || fmt_out.contains("Y8")
                || name.to_lowercase().contains("ir");
            if is_ir {
                ir_nodes.push(dev_path.clone());
            }
            cameras.push((dev_path, name, is_ir, fmt_out));
        }
    }
    cameras.sort_by(|a, b| a.0.cmp(&b.0));

    let howdy_installed = Path::new("/usr/bin/howdy").exists() || Path::new("/usr/local/bin/howdy").exists();

    let mut steps = Vec::new();
    steps.push(DiagnosticStep {
        layer: "V4L2 Camera & IR Sensor Detection".to_string(),
        status: if !ir_nodes.is_empty() {
            "ok"
        } else if !cameras.is_empty() {
            "warning"
        } else {
            "failed"
        }
        .to_string(),
        summary: if !ir_nodes.is_empty() {
            format!(
                "Detected {} V4L2 node(s) including IR-format sensor(s): {}",
                cameras.len(),
                ir_nodes.join(", ")
            )
        } else if !cameras.is_empty() {
            format!(
                "Detected {} standard RGB camera node(s), no dedicated IR greyscale stream confirmed",
                cameras.len()
            )
        } else {
            "No /dev/video* camera nodes found".to_string()
        },
        evidence: cameras
            .iter()
            .map(|(p, n, ir, _)| format!("{p}: {n} (IR={ir})"))
            .collect::<Vec<_>>()
            .join(" | "),
    });

    steps.push(DiagnosticStep {
        layer: "Howdy Local Facial Authentication".to_string(),
        status: if howdy_installed { "ok" } else { "warning" }.to_string(),
        summary: if howdy_installed {
            "Howdy binary is installed (all face models remain strictly local)".to_string()
        } else {
            "Howdy is not installed yet".to_string()
        },
        evidence: "Security note: standard RGB webcams lack depth/IR anti-spoofing and can be fooled by photos; IR sensors are strongly recommended for login unlock.".to_string(),
    });

    let mut strategies = Vec::new();
    if !Path::new("/usr/bin/v4l2-ctl").exists() {
        strategies.push(RepairStrategy {
            id: "install_v4l_utils".to_string(),
            title: "Install v4l-utils to inspect and configure IR/RGB camera streams".to_string(),
            explanation: "Installs `v4l-utils` so KernelBridge can probe pixel formats and configure IR emitter controls.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::InstallPackages {
                logical_package: "v4l-utils".to_string(),
            }],
            verification_hint: "Re-probes V4L2 formats on /dev/video*.".to_string(),
        });
    }

    DiagnosisReport {
        category: HardwareCategory::FacialRecognition,
        healthy: !ir_nodes.is_empty() && howdy_installed,
        problem_summary: if ir_nodes.is_empty() && !cameras.is_empty() {
            "RGB webcam detected, but no IR stream confirmed; ordinary RGB face unlock carries spoofing risk.".to_string()
        } else if !howdy_installed {
            "Camera hardware detected; local facial authentication (Howdy) is not yet configured.".to_string()
        } else {
            "IR camera and Howdy facial authentication detected.".to_string()
        },
        root_cause: steps
            .iter()
            .find(|s| s.status != "ok")
            .map(|s| s.summary.clone())
            .unwrap_or_else(|| "Facial authentication ready".to_string()),
        steps,
        strategies,
        hardware_gap_explanation: if ir_nodes.is_empty() && !cameras.is_empty() {
            Some("Warning: ordinary RGB webcams can be bypassed by photographs or screens. KernelBridge never weakens PAM authentication; use an IR camera node (`GREY`/`Y16`) if configuring Howdy.".to_string())
        } else {
            None
        },
    }
}

fn whoami() -> String {
    std::env::var("USER").unwrap_or_else(|_| "root".to_string())
}
