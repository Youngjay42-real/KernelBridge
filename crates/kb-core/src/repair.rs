use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HardwareCategory {
    SpecialKeys,
    Microphone,
    Speakers,
    Headphones,
    PrivacyScreen,
    Fingerprint,
    FacialRecognition,
    Wifi,
    Bluetooth,
    Touchscreen,
    Touchpad,
    KeyboardBacklight,
    ScreenRotation,
    TabletMode,
    ExternalDisplay,
    Webcam,
    PowerSuspend,
    Graphics,
    UsbDock,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RepairRiskLevel {
    Low,
    Medium,
    SensitiveAuthOrKernel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticStep {
    pub layer: String,
    pub status: String, // "ok" | "warning" | "failed" | "unsupported"
    pub summary: String,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosisReport {
    pub category: HardwareCategory,
    pub healthy: bool,
    pub problem_summary: String,
    pub root_cause: String,
    pub steps: Vec<DiagnosticStep>,
    pub strategies: Vec<RepairStrategy>,
    pub hardware_gap_explanation: Option<String>,
}

/// Strictly declarative, validated repair operations. Never arbitrary shell scripts.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum RepairOperation {
    WriteModprobeConf {
        filename: String,
        content: String,
        reload_module: Option<String>,
    },
    WriteHwdbRule {
        filename: String,
        content: String,
    },
    WriteFirmwarePatch {
        filename: String,
        content: String,
    },
    ReloadKernelModule {
        module: String,
        options: Vec<String>,
    },
    SetAlsaControl {
        card_index: u32,
        control: String,
        value: String,
    },
    SetPipeWireProfile {
        card_name: String,
        profile: String,
    },
    SetPipeWirePort {
        device_name: String,
        port_name: String,
    },
    SetPipeWireDefaultNode {
        node_name: String,
        media_class: String, // "Audio/Sink" | "Audio/Source"
    },
    RestartUserService {
        units: Vec<String>,
    },
    RestartSystemService {
        unit: String,
    },
    BindDesktopShortcut {
        desktop: String,
        key_name: String,
        action_command: String,
        description: String,
    },
    SetSysfsValue {
        path: String,
        value: String,
    },
    RfkillUnblock {
        target: String,
    },
    InstallPackages {
        logical_package: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairStrategy {
    pub id: String,
    pub title: String,
    pub explanation: String,
    pub risk: RepairRiskLevel,
    pub requires_privilege: bool,
    pub requires_reboot_for_full_effect: bool,
    pub source: String, // "built_in" | "community_verified"
    pub operations: Vec<RepairOperation>,
    pub verification_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationOutcome {
    pub passed: bool,
    pub summary: String,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairTransactionResult {
    pub transaction_id: String,
    pub strategy_id: String,
    pub strategy_title: String,
    pub applied: bool,
    pub verified: bool,
    pub rolled_back: bool,
    pub requires_reboot: bool,
    pub message: String,
    pub backup_paths: Vec<String>,
    pub verification: Option<VerificationOutcome>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairProgressEvent {
    pub stage: String,
    pub message: String,
    pub step_index: usize,
    pub total_steps: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum PrivilegedCommand {
    ApplyOperations {
        transaction_id: String,
        backup_dir: String,
        operations: Vec<RepairOperation>,
    },
    RollbackTransaction {
        backup_dir: String,
    },
    CaptureEvdevBurst {
        timeout_ms: u64,
    },
    RunUinputBridge {
        config_path: String,
    },
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivilegedResponse {
    pub ok: bool,
    pub message: String,
    pub backup_manifest: Vec<String>,
    pub data: serde_json::Value,
}

pub fn find_repaird_binary() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("KERNELBRIDGE_REPAIRD_PATH") {
        let path = PathBuf::from(p);
        if path.exists() {
            return Some(path);
        }
    }
    let candidates = [
        "/usr/lib/kernelbridge/kernelbridge-repaird",
        "/usr/local/libexec/kernelbridge-repaird",
        "/usr/local/bin/kernelbridge-repaird",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("kernelbridge-repaird");
            if sibling.exists() {
                return Some(sibling);
            }
        }
    }
    // Inside an AppImage ($APPDIR/usr/lib/kernelbridge/kernelbridge-repaird):
    // Stage to a root-readable path if FUSE mount blocks pkexec root execution.
    if let Ok(appdir) = std::env::var("APPDIR") {
        let bundled = PathBuf::from(&appdir).join("usr/lib/kernelbridge/kernelbridge-repaird");
        if bundled.exists() {
            let staged = PathBuf::from("/tmp/kernelbridge-repaird-appimage");
            let needs_copy = !staged.exists()
                || std::fs::metadata(&staged).map(|m| m.len()).ok()
                    != std::fs::metadata(&bundled).map(|m| m.len()).ok();
            if needs_copy {
                let _ = std::fs::copy(&bundled, &staged);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
                }
            }
            if staged.exists() {
                return Some(staged);
            }
            return Some(bundled);
        }
    }
    // Development workspace path
    let dev_debug = Path::new("target/debug/kernelbridge-repaird");
    if dev_debug.exists() {
        return Some(dev_debug.to_path_buf());
    }
    let dev_release = Path::new("target/release/kernelbridge-repaird");
    if dev_release.exists() {
        return Some(dev_release.to_path_buf());
    }
    None
}

/// Runs a narrowly-scoped privileged operation through `kernelbridge-repaird` via `pkexec`.
pub fn run_privileged_command(cmd: &PrivilegedCommand) -> anyhow::Result<PrivilegedResponse> {
    let bin = find_repaird_binary().ok_or_else(|| {
        anyhow::anyhow!(
            "Privileged helper `kernelbridge-repaird` was not found. Build it with `cargo build -p kb-repair-service`."
        )
    })?;

    let payload = serde_json::to_string(cmd)?;
    let is_root = nix_euid_is_zero();

    let mut child = if is_root {
        Command::new(&bin)
            .arg("--stdin-json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?
    } else {
        Command::new("pkexec")
            .arg(&bin)
            .arg("--stdin-json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?
    };

    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(payload.as_bytes())?;
        stdin.write_all(b"\n")?;
    }

    let output = child.wait_with_output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("Not authorized") || stderr.contains("dismissed") || output.status.code() == Some(126) || output.status.code() == Some(127) {
            anyhow::bail!("Authorization was cancelled or denied by Polkit: {}", stderr.trim());
        }
        anyhow::bail!(
            "Privileged repair helper exited with {}: {}",
            output.status,
            stderr.trim()
        );
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let resp: PrivilegedResponse = serde_json::from_str(stdout.trim()).map_err(|e| {
        anyhow::anyhow!("Failed to parse helper JSON response ({}): {}", e, stdout.trim())
    })?;
    Ok(resp)
}

fn nix_euid_is_zero() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(2))
                .map(|euid| euid == "0")
        })
        .unwrap_or(false)
}
