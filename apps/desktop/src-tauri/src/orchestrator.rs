use chrono::Utc;
use kb_audio::alsa_inspect::apply_alsa_control_setting;
use kb_audio::{diagnose_audio_category, inspect_pipewire, verify_audio_repair};
use kb_core::{
    detect_machine_profile, run_cmd_capture, run_privileged_command, DiagnosisReport,
    HardwareCategory, KnowledgeStore, MachineProfile, PrivilegedCommand, RepairOperation,
    RepairProgressEvent, RepairStrategy, RepairTransactionRecord, RepairTransactionResult,
    VerificationOutcome,
};
use kb_hardware::{
    diagnose_extended_category, diagnose_facial_recognition, diagnose_fingerprint, diagnose_gpu,
    diagnose_privacy_screen, verify_gpu_repair,
};
use kb_input::desktop_bindings::apply_desktop_shortcut;
use kb_input::{diagnose_special_keys, verify_special_keys, SpecialKeyFamily};
use kb_registry::match_community_repairs;
use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

pub fn diagnose_with_registry(
    profile: &MachineProfile,
    category: HardwareCategory,
    special_family: Option<SpecialKeyFamily>,
    discovered_scancode: Option<&str>,
    discovered_device: Option<&str>,
) -> DiagnosisReport {
    let mut report = match category {
        HardwareCategory::SpecialKeys => diagnose_special_keys(
            profile,
            special_family.unwrap_or(SpecialKeyFamily::AllSpecialKeys),
            discovered_scancode,
            discovered_device,
        ),
        HardwareCategory::Microphone
        | HardwareCategory::Speakers
        | HardwareCategory::Headphones => diagnose_audio_category(profile, category.clone()),
        HardwareCategory::Graphics => diagnose_gpu(profile),
        HardwareCategory::PrivacyScreen => diagnose_privacy_screen(profile),
        HardwareCategory::Fingerprint => diagnose_fingerprint(profile),
        HardwareCategory::FacialRecognition => diagnose_facial_recognition(profile),
        ref other => diagnose_extended_category(profile, other.clone()),
    };

    // Merge matching reviewed community intelligence strategies without duplicates
    let community = match_community_repairs(profile, Some(category));
    for c_strat in community {
        if !report.strategies.iter().any(|s| s.id == c_strat.id) {
            report.strategies.push(c_strat);
        }
    }
    report
}

fn emit_progress(app: &AppHandle, stage: &str, message: &str, idx: usize, total: usize) {
    let _ = app.emit(
        "repair-progress",
        RepairProgressEvent {
            stage: stage.to_string(),
            message: message.to_string(),
            step_index: idx,
            total_steps: total,
        },
    );
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct UserRollbackSnapshot {
    previous_default_sink: Option<String>,
    previous_default_source: Option<String>,
    previous_card_profiles: Vec<(String, String)>,
}

pub fn execute_repair_transaction(
    app: &AppHandle,
    store: &KnowledgeStore,
    category: HardwareCategory,
    strategy: RepairStrategy,
) -> RepairTransactionResult {
    let profile = detect_machine_profile();
    let tx_id = Uuid::new_v4().to_string();
    let backup_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("kernelbridge/backups")
        .join(&tx_id);
    let _ = std::fs::create_dir_all(&backup_dir);

    let total_steps = strategy.operations.len() + 3;
    emit_progress(
        app,
        "backup",
        "Saving configuration snapshot before applying changes...",
        1,
        total_steps,
    );

    // Save user-session audio snapshot for clean rollback
    let pw_before = inspect_pipewire();
    let user_snap = UserRollbackSnapshot {
        previous_default_sink: pw_before.default_sink.clone(),
        previous_default_source: pw_before.default_source.clone(),
        previous_card_profiles: pw_before
            .cards
            .iter()
            .map(|c| (c.name.clone(), c.active_profile.clone()))
            .collect(),
    };
    let snap_file = backup_dir.join("user-session-snapshot.json");
    let _ = std::fs::write(
        &snap_file,
        serde_json::to_string_pretty(&user_snap).unwrap_or_default(),
    );

    let ops_json = serde_json::to_string(&strategy.operations).unwrap_or_else(|_| "[]".to_string());
    let _ = store.record_transaction(&RepairTransactionRecord {
        id: tx_id.clone(),
        timestamp: Utc::now().to_rfc3339(),
        category: format!("{category:?}"),
        strategy_id: strategy.id.clone(),
        strategy_title: strategy.title.clone(),
        status: "applying".to_string(),
        operations_json: ops_json,
        backup_dir: backup_dir.display().to_string(),
        verification_json: None,
    });

    let mut privileged_ops = Vec::new();
    let mut user_ops = Vec::new();
    for op in &strategy.operations {
        match op {
            RepairOperation::SetAlsaControl { .. }
            | RepairOperation::SetPipeWireProfile { .. }
            | RepairOperation::SetPipeWirePort { .. }
            | RepairOperation::SetPipeWireDefaultNode { .. }
            | RepairOperation::RestartUserService { .. }
            | RepairOperation::BindDesktopShortcut { .. } => user_ops.push(op.clone()),
            _ => privileged_ops.push(op.clone()),
        }
    }

    let mut step_idx = 2usize;
    let mut backup_paths = vec![snap_file.display().to_string()];
    let mut notes = Vec::new();

    // Execute privileged operations via kernelbridge-repaird
    if !privileged_ops.is_empty() {
        emit_progress(
            app,
            "privileged",
            "Requesting Polkit authorization for system-level repair...",
            step_idx,
            total_steps,
        );
        match run_privileged_command(&PrivilegedCommand::ApplyOperations {
            transaction_id: tx_id.clone(),
            backup_dir: backup_dir.display().to_string(),
            operations: privileged_ops,
        }) {
            Ok(resp) if resp.ok => {
                backup_paths.extend(resp.backup_manifest);
                notes.push(resp.message);
            }
            Ok(resp) => {
                let _ = rollback_by_dir(&backup_dir);
                let _ = store.update_transaction_status(&tx_id, "rolled_back", None);
                return RepairTransactionResult {
                    transaction_id: tx_id,
                    strategy_id: strategy.id,
                    strategy_title: strategy.title,
                    applied: false,
                    verified: false,
                    rolled_back: true,
                    requires_reboot: strategy.requires_reboot_for_full_effect,
                    message: format!("System repair failed and was rolled back: {}", resp.message),
                    backup_paths,
                    verification: None,
                };
            }
            Err(e) => {
                let _ = store.update_transaction_status(&tx_id, "failed", None);
                return RepairTransactionResult {
                    transaction_id: tx_id,
                    strategy_id: strategy.id,
                    strategy_title: strategy.title,
                    applied: false,
                    verified: false,
                    rolled_back: false,
                    requires_reboot: strategy.requires_reboot_for_full_effect,
                    message: format!("Repair cancelled or failed: {e}"),
                    backup_paths,
                    verification: None,
                };
            }
        }
        step_idx += 1;
    }

    // Execute user-session operations
    for op in &user_ops {
        emit_progress(
            app,
            "applying",
            &format!("Applying repair step {step_idx} of {total_steps}..."),
            step_idx,
            total_steps,
        );
        let res = apply_user_operation(&profile, op);
        match res {
            Ok(msg) => notes.push(msg),
            Err(e) => {
                let _ = rollback_by_dir(&backup_dir);
                let _ = store.update_transaction_status(&tx_id, "rolled_back", None);
                return RepairTransactionResult {
                    transaction_id: tx_id,
                    strategy_id: strategy.id,
                    strategy_title: strategy.title,
                    applied: false,
                    verified: false,
                    rolled_back: true,
                    requires_reboot: strategy.requires_reboot_for_full_effect,
                    message: format!("Operation failed ({e}); restored previous configuration."),
                    backup_paths,
                    verification: None,
                };
            }
        }
        step_idx += 1;
    }

    // Verify outcome
    emit_progress(
        app,
        "verify",
        "Verifying hardware state after repair...",
        total_steps,
        total_steps,
    );

    let verification = if strategy.requires_reboot_for_full_effect {
        verify_persistent_config(&strategy).unwrap_or_else(|| VerificationOutcome {
            passed: false,
            summary: "The change is recorded and will take effect after a reboot. No automatic post-reboot verification exists yet, so functionality is not claimed as verified."
                .to_string(),
            details: notes.join(" | "),
        })
    } else {
        match category {
            HardwareCategory::SpecialKeys => verify_special_keys(&strategy.id, &profile),
            HardwareCategory::Microphone
            | HardwareCategory::Speakers
            | HardwareCategory::Headphones => verify_audio_repair(&category),
            HardwareCategory::Wifi => verify_wifi_repair(&strategy),
            HardwareCategory::Graphics => verify_gpu_repair(&strategy),
            _ => VerificationOutcome {
                passed: false,
                summary: "Operations completed, but no automated functional verification exists for this category. The repair is recorded as applied, not verified.".to_string(),
                details: notes.join("; "),
            },
        }
    };

    let final_status = if verification.passed {
        "verified"
    } else {
        "applied_unverified"
    };
    let ver_json = serde_json::to_string(&verification).ok();
    let _ = store.update_transaction_status(&tx_id, final_status, ver_json.as_deref());

    RepairTransactionResult {
        transaction_id: tx_id,
        strategy_id: strategy.id,
        strategy_title: strategy.title,
        applied: true,
        verified: verification.passed,
        rolled_back: false,
        requires_reboot: strategy.requires_reboot_for_full_effect,
        message: if notes.is_empty() {
            verification.summary.clone()
        } else {
            format!("{} — {}", notes.join("; "), verification.summary)
        },
        backup_paths,
        verification: Some(verification),
    }
}

fn verify_wifi_repair(strategy: &RepairStrategy) -> VerificationOutcome {
    match strategy.id.as_str() {
        "rfkill_unblock_wifi" => {
            let out = run_cmd_capture("rfkill", &["list", "wifi"]).unwrap_or_default();
            let blocked = out.contains("Soft blocked: yes") || out.contains("Hard blocked: yes");
            VerificationOutcome {
                passed: !blocked,
                summary: if blocked {
                    "Wi-Fi is still blocked after the repair step.".to_string()
                } else {
                    "Wi-Fi radio is unblocked.".to_string()
                },
                details: out,
            }
        }
        "restart_networkmanager" => {
            let active = Command::new("systemctl")
                .args(["is-active", "--quiet", "NetworkManager.service"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            VerificationOutcome {
                passed: active,
                summary: if active {
                    "NetworkManager is active after the restart.".to_string()
                } else {
                    "NetworkManager did not become active.".to_string()
                },
                details: "systemctl is-active --quiet NetworkManager.service".to_string(),
            }
        }
        _ => VerificationOutcome {
            passed: false,
            summary: "No live Wi-Fi assertion is implemented for this strategy; the configuration was written but not verified.".to_string(),
            details: strategy.verification_hint.clone(),
        },
    }
}

fn verify_persistent_config(strategy: &RepairStrategy) -> Option<VerificationOutcome> {
    for op in &strategy.operations {
        if let RepairOperation::WriteModprobeConf {
            filename, content, ..
        } = op
        {
            let path = format!("/etc/modprobe.d/{filename}");
            let passed = std::fs::read_to_string(&path)
                .map(|actual| actual == *content)
                .unwrap_or(false);
            return Some(VerificationOutcome {
                passed,
                summary: if passed {
                    "The persistent modprobe rule is present on disk; reboot (or a module reload) is required before it changes the running driver.".to_string()
                } else {
                    "The modprobe rule was not found or did not match after the repair step.".to_string()
                },
                details: format!("checked {path}"),
            });
        }
        if let RepairOperation::SetSysfsValue { path, value } = op {
            // Read-back verification: the kernel accepted the value if the
            // sysfs attribute now reports it.
            let actual = std::fs::read_to_string(path)
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            let passed = actual == *value;
            return Some(VerificationOutcome {
                passed,
                summary: if passed {
                    format!("{path} now reports {value}.")
                } else {
                    format!("{path} reports `{actual}`, expected `{value}`; the kernel may have rejected or clamped the value.")
                },
                details: format!("read back {path}"),
            });
        }
    }
    None
}

fn apply_user_operation(profile: &MachineProfile, op: &RepairOperation) -> anyhow::Result<String> {
    match op {
        RepairOperation::SetAlsaControl {
            card_index,
            control,
            value,
        } => apply_alsa_control_setting(*card_index, control, value),
        RepairOperation::SetPipeWireProfile { card_name, profile } => {
            let out = Command::new("pactl")
                .args(["set-card-profile", card_name, profile])
                .output()?;
            if !out.status.success() {
                anyhow::bail!(
                    "pactl set-card-profile failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            Ok(format!("Set card `{card_name}` profile to `{profile}`"))
        }
        RepairOperation::SetPipeWirePort {
            device_name,
            port_name,
        } => {
            let pw = inspect_pipewire();
            if port_name.contains("input") {
                if let Some(src) = pw
                    .sources
                    .iter()
                    .find(|s| s.name.contains("alsa") || device_name.is_empty())
                {
                    let _ = Command::new("pactl")
                        .args(["set-source-port", &src.name, port_name])
                        .output();
                    let _ = Command::new("pactl")
                        .args(["set-source-mute", &src.name, "0"])
                        .output();
                }
            } else if let Some(sink) = pw
                .sinks
                .iter()
                .find(|s| s.name.contains("alsa") || device_name.is_empty())
            {
                let _ = Command::new("pactl")
                    .args(["set-sink-port", &sink.name, port_name])
                    .output();
                let _ = Command::new("pactl")
                    .args(["set-sink-mute", &sink.name, "0"])
                    .output();
            }
            Ok(format!("Selected PipeWire port `{port_name}`"))
        }
        RepairOperation::SetPipeWireDefaultNode {
            node_name,
            media_class,
        } => {
            let sub = if media_class == "Audio/Source" {
                "set-default-source"
            } else {
                "set-default-sink"
            };
            let out = Command::new("pactl").args([sub, node_name]).output()?;
            if !out.status.success() {
                anyhow::bail!("pactl {sub} failed");
            }
            let mute_sub = if media_class == "Audio/Source" {
                "set-source-mute"
            } else {
                "set-sink-mute"
            };
            let _ = Command::new("pactl")
                .args([mute_sub, node_name, "0"])
                .output();
            Ok(format!("Set default `{media_class}` to `{node_name}`"))
        }
        RepairOperation::RestartUserService { units } => {
            let mut cmd = Command::new("systemctl");
            cmd.args(["--user", "restart"]);
            for u in units {
                cmd.arg(u);
            }
            let out = cmd.output()?;
            if !out.status.success() {
                anyhow::bail!(
                    "systemctl --user restart failed: {}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(600));
            Ok(format!("Restarted user services: {}", units.join(", ")))
        }
        RepairOperation::BindDesktopShortcut {
            key_name,
            action_command,
            description,
            ..
        } => apply_desktop_shortcut(
            &profile.desktop_environment,
            key_name,
            action_command,
            description,
        ),
        other => anyhow::bail!("Unexpected user operation: {other:?}"),
    }
}

pub fn rollback_transaction_by_id(
    store: &KnowledgeStore,
    transaction_id: &str,
) -> anyhow::Result<String> {
    let rec = store
        .get_transaction(transaction_id)?
        .ok_or_else(|| anyhow::anyhow!("Transaction `{transaction_id}` not found"))?;
    let msg = rollback_by_dir(&PathBuf::from(&rec.backup_dir))?;
    store.update_transaction_status(transaction_id, "rolled_back", None)?;
    Ok(msg)
}

fn rollback_by_dir(backup_dir: &PathBuf) -> anyhow::Result<String> {
    let mut messages = Vec::new();
    let snap_file = backup_dir.join("user-session-snapshot.json");
    if snap_file.exists() {
        if let Ok(raw) = std::fs::read_to_string(&snap_file) {
            if let Ok(snap) = serde_json::from_str::<UserRollbackSnapshot>(&raw) {
                for (card, prof) in snap.previous_card_profiles {
                    let _ = Command::new("pactl")
                        .args(["set-card-profile", &card, &prof])
                        .output();
                }
                if let Some(sink) = snap.previous_default_sink {
                    let _ = Command::new("pactl")
                        .args(["set-default-sink", &sink])
                        .output();
                }
                if let Some(src) = snap.previous_default_source {
                    let _ = Command::new("pactl")
                        .args(["set-default-source", &src])
                        .output();
                }
                messages.push("Restored PipeWire default devices and profiles".to_string());
            }
        }
    }

    let manifest = backup_dir.join("manifest.json");
    if manifest.exists() {
        let resp = run_privileged_command(&PrivilegedCommand::RollbackTransaction {
            backup_dir: backup_dir.display().to_string(),
        })?;
        messages.push(resp.message);
    }

    if messages.is_empty() {
        Ok("Restored prior configuration snapshot.".to_string())
    } else {
        Ok(messages.join("; "))
    }
}

#[allow(dead_code)]
fn _unused_capture() -> Option<String> {
    run_cmd_capture("true", &[])
}
