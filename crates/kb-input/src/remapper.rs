use kb_core::KeyMappingRecord;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    SinglePress,
    LongPress,
    DoublePress,
    Chord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyMappingConflict {
    pub mapping_a_id: String,
    pub mapping_b_id: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemapConfigBundle {
    pub config_path: String,
    pub systemd_unit_path: String,
    pub active_rule_count: usize,
}

pub fn detect_mapping_conflicts(mappings: &[KeyMappingRecord]) -> Vec<KeyMappingConflict> {
    let mut conflicts = Vec::new();
    let enabled: Vec<_> = mappings.iter().filter(|m| m.enabled).collect();
    for i in 0..enabled.len() {
        for j in (i + 1)..enabled.len() {
            let a = enabled[i];
            let b = enabled[j];
            if a.profile_id == b.profile_id
                && a.source_keycode == b.source_keycode
                && a.trigger_mode == b.trigger_mode
            {
                conflicts.push(KeyMappingConflict {
                    mapping_a_id: a.id.clone(),
                    mapping_b_id: b.id.clone(),
                    reason: format!(
                        "Both '{}' and '{}' bind `{}` on `{}`",
                        a.button_label, b.button_label, a.source_keycode, a.trigger_mode
                    ),
                });
            }
        }
    }
    conflicts
}

/// Persists active key mappings to XDG config and installs a systemd --user service
/// for reboot-persistent Wayland/X11 remapping via uinput/desktop triggers.
pub fn export_remap_rules_and_service(
    mappings: &[KeyMappingRecord],
) -> anyhow::Result<RemapConfigBundle> {
    let cfg_dir = dirs::config_dir()
        .ok_or_else(|| anyhow::anyhow!("Cannot resolve XDG_CONFIG_HOME"))?
        .join("kernelbridge");
    fs::create_dir_all(&cfg_dir)?;
    let config_path = cfg_dir.join("remap-rules.json");
    let enabled_rules: Vec<_> = mappings.iter().filter(|m| m.enabled).cloned().collect();
    fs::write(&config_path, serde_json::to_string_pretty(&enabled_rules)?)?;

    let systemd_dir = dirs::config_dir()
        .ok_or_else(|| anyhow::anyhow!("Cannot resolve XDG_CONFIG_HOME"))?
        .join("systemd/user");
    fs::create_dir_all(&systemd_dir)?;
    let unit_path = systemd_dir.join("kernelbridge-remap.service");

    let exe = std::env::current_exe()
        .unwrap_or_else(|_| PathBuf::from("/usr/bin/kernelbridge-remap"));
    let unit = format!(
        "[Unit]\nDescription=KernelBridge Intelligent Key Remapper\nAfter=graphical-session.target\n\n[Service]\nType=simple\nExecStart={} --remap-daemon {}\nRestart=on-failure\nRestartSec=2\n\n[Install]\nWantedBy=graphical-session.target\n",
        exe.display(),
        config_path.display()
    );
    fs::write(&unit_path, unit)?;

    let _ = std::process::Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();

    Ok(RemapConfigBundle {
        config_path: config_path.display().to_string(),
        systemd_unit_path: unit_path.display().to_string(),
        active_rule_count: enabled_rules.len(),
    })
}

/// Executes a configured non-privileged action (used by live test & uinput remap daemon).
pub fn execute_mapped_action(action_kind: &str, action_value: &str) -> anyhow::Result<String> {
    match action_kind {
        "system_action" => match action_value {
            "lock_screen" => {
                std::process::Command::new("loginctl")
                    .arg("lock-session")
                    .spawn()?;
                Ok("Triggered loginctl lock-session".to_string())
            }
            "mic_mute_toggle" => {
                std::process::Command::new("wpctl")
                    .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
                    .spawn()?;
                Ok("Toggled default microphone mute via WirePlumber".to_string())
            }
            "volume_up" => {
                std::process::Command::new("wpctl")
                    .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", "5%+"])
                    .spawn()?;
                Ok("Raised system volume +5%".to_string())
            }
            "volume_down" => {
                std::process::Command::new("wpctl")
                    .args(["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"])
                    .spawn()?;
                Ok("Lowered system volume -5%".to_string())
            }
            "volume_mute_toggle" => {
                std::process::Command::new("wpctl")
                    .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
                    .spawn()?;
                Ok("Toggled audio output mute".to_string())
            }
            "open_calendar" => {
                let _ = std::process::Command::new("gnome-calendar")
                    .spawn()
                    .or_else(|_| std::process::Command::new("xdg-open").arg("https://calendar.google.com").spawn())?;
                Ok("Launched calendar application".to_string())
            }
            "switch_display" => {
                let _ = std::process::Command::new("gnome-control-center")
                    .arg("display")
                    .spawn()
                    .or_else(|_| std::process::Command::new("wdisplays").spawn())?;
                Ok("Opened display configuration switcher".to_string())
            }
            "privacy_screen_toggle" => toggle_privacy_screen(),
            other => anyhow::bail!("Unknown system_action: {other}"),
        },
        "launch_app" => {
            let mut parts = action_value.split_whitespace();
            let bin = parts
                .next()
                .ok_or_else(|| anyhow::anyhow!("Empty application command"))?;
            let args: Vec<&str> = parts.collect();
            std::process::Command::new(bin).args(&args).spawn()?;
            Ok(format!("Launched `{action_value}`"))
        }
        "restore_key" | "emit_key" => anyhow::bail!(
            "Virtual key emission is not implemented yet: the rule was stored, but nothing can replay `{action_value}`. Tracked in KNOWN_ISSUES."
        ),
        other => anyhow::bail!("Unsupported action_kind: {other}"),
    }
}

/// Toggles the real DRM privacy-screen control. Never fakes the effect with
/// brightness or gamma changes: if the panel exposes no privacy interface the
/// action fails loudly instead of pretending the screen is private.
fn toggle_privacy_screen() -> anyhow::Result<String> {
    let Some(path) = find_privacy_sw_state() else {
        anyhow::bail!(
            "No /sys/class/drm/*/privacy_screen_sw_state interface exists, so this panel has no software-controllable privacy filter."
        );
    };
    let current = fs::read_to_string(&path).unwrap_or_default().trim().to_string();
    let target = if current == "1" { "0" } else { "1" };
    if fs::write(&path, target).is_err() {
        let resp = kb_core::run_privileged_command(&kb_core::PrivilegedCommand::ApplyOperations {
            transaction_id: format!(
                "privacy-toggle-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            ),
            backup_dir: String::new(),
            operations: vec![kb_core::RepairOperation::SetSysfsValue {
                path: path.display().to_string(),
                value: target.to_string(),
            }],
        })?;
        if !resp.ok {
            anyhow::bail!("{}", resp.message);
        }
    }
    let now = fs::read_to_string(&path).unwrap_or_default().trim().to_string();
    if now != target {
        anyhow::bail!(
            "Kernel did not accept the privacy screen state change (read back `{now}`, expected `{target}`)."
        );
    }
    Ok(if target == "1" {
        "Privacy screen enabled (hardware filter active)".to_string()
    } else {
        "Privacy screen disabled".to_string()
    })
}

fn find_privacy_sw_state() -> Option<PathBuf> {
    let entries = fs::read_dir("/sys/class/drm").ok()?;
    for entry in entries.flatten() {
        let candidate = entry.path().join("privacy_screen_sw_state");
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Lightweight in-memory state machine for single, long, and double press classification.
pub struct RemapDaemonRunner {
    pub rules: Vec<KeyMappingRecord>,
    last_tap_ms: HashMap<String, u128>,
}

impl RemapDaemonRunner {
    pub fn new(rules: Vec<KeyMappingRecord>) -> Self {
        Self {
            rules,
            last_tap_ms: HashMap::new(),
        }
    }

    pub fn classify_release(&mut self, keycode: &str, held_ms: u128, now_ms: u128) -> Option<&KeyMappingRecord> {
        let long_rule = self
            .rules
            .iter()
            .find(|r| r.enabled && r.source_keycode == keycode && r.trigger_mode == "long_press");
        if let Some(r) = long_rule {
            if held_ms >= r.hold_ms as u128 {
                return Some(r);
            }
        }

        if let Some(prev) = self.last_tap_ms.get(keycode).copied() {
            if now_ms.saturating_sub(prev) <= 350 {
                self.last_tap_ms.remove(keycode);
                if let Some(r) = self
                    .rules
                    .iter()
                    .find(|r| r.enabled && r.source_keycode == keycode && r.trigger_mode == "double_press")
                {
                    return Some(r);
                }
            }
        }
        self.last_tap_ms.insert(keycode.to_string(), now_ms);

        self.rules
            .iter()
            .find(|r| r.enabled && r.source_keycode == keycode && r.trigger_mode == "single_press")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rule(id: &str, trigger: &str) -> KeyMappingRecord {
        KeyMappingRecord {
            id: id.to_string(),
            profile_id: "default".to_string(),
            button_label: "Hang Up".to_string(),
            source_device_match: "AT Translated".to_string(),
            source_scancode: None,
            source_keycode: "KEY_HANGUP_PHONE".to_string(),
            trigger_mode: trigger.to_string(),
            hold_ms: 500,
            action_kind: "system_action".to_string(),
            action_value: "lock_screen".to_string(),
            enabled: true,
            updated_at: "2026-12-12T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn detects_duplicate_mapping_conflict() {
        let r1 = sample_rule("1", "single_press");
        let r2 = sample_rule("2", "single_press");
        let conflicts = detect_mapping_conflicts(&[r1, r2]);
        assert_eq!(conflicts.len(), 1);
    }

    #[test]
    fn virtual_key_emit_reports_unimplemented_instead_of_pretending() {
        let err = execute_mapped_action("restore_key", "KEY_CALENDAR")
            .expect_err("restore_key must not silently claim success");
        assert!(err.to_string().contains("not implemented"));
    }

    #[test]
    fn classifies_long_and_double_press() {
        let mut runner = RemapDaemonRunner::new(vec![
            sample_rule("single", "single_press"),
            sample_rule("long", "long_press"),
            sample_rule("dbl", "double_press"),
        ]);
        assert_eq!(
            runner.classify_release("KEY_HANGUP_PHONE", 600, 1000).unwrap().id,
            "long"
        );
        assert_eq!(
            runner.classify_release("KEY_HANGUP_PHONE", 50, 2000).unwrap().id,
            "single"
        );
        assert_eq!(
            runner.classify_release("KEY_HANGUP_PHONE", 50, 2200).unwrap().id,
            "dbl"
        );
    }
}
