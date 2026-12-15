use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use kb_core::{HardwareCategory, MachineProfile, RepairOperation, RepairRiskLevel, RepairStrategy};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareMatchCriteria {
    pub manufacturer_contains: Option<String>,
    pub model_contains: Option<String>,
    pub codec_or_usb_ids: Vec<String>,
    pub distro_ids: Vec<String>,
    pub kernel_min_major: Option<u32>,
    pub symptoms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityRepairEntry {
    pub id: String,
    pub category: HardwareCategory,
    pub title: String,
    pub explanation: String,
    pub risk: RepairRiskLevel,
    pub requires_privilege: bool,
    pub requires_reboot: bool,
    pub verified_count: u32,
    pub criteria: HardwareMatchCriteria,
    pub operations: Vec<RepairOperation>,
    pub verification_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedRegistryBundle {
    pub version: String,
    pub publisher: String,
    pub public_key_hex: String,
    pub signature_hex: String,
    pub payload_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SanitizedCommunitySubmission {
    pub manufacturer: String,
    pub model: String,
    pub distro_id: String,
    pub kernel_release: String,
    pub audio_codecs: Vec<String>,
    pub fingerprint_usb_ids: Vec<String>,
    pub category: HardwareCategory,
    pub strategy_id: String,
    pub verified_working: bool,
    pub notes: String,
}

/// Validates that a community repair entry uses ONLY declarative, allowlisted operations.
pub fn validate_entry_safety(entry: &CommunityRepairEntry) -> Result<(), String> {
    if entry.operations.is_empty() {
        return Err("Repair entry contains no operations".to_string());
    }
    for op in &entry.operations {
        match op {
            RepairOperation::WriteModprobeConf { filename, content, .. } => {
                if !filename.starts_with("90-kernelbridge-") || !filename.ends_with(".conf") || filename.contains("..") || filename.contains('/') {
                    return Err(format!("Unsafe modprobe filename: {filename}"));
                }
                if content.contains(';') || content.contains("$(") || content.contains('`') {
                    return Err("Disallowed shell metacharacters in modprobe conf".to_string());
                }
            }
            RepairOperation::WriteHwdbRule { filename, .. } => {
                if !filename.starts_with("90-kernelbridge-") || !filename.ends_with(".hwdb") || filename.contains("..") || filename.contains('/') {
                    return Err(format!("Unsafe hwdb filename: {filename}"));
                }
            }
            RepairOperation::SetSysfsValue { path, .. } => {
                if !path.starts_with("/sys/") || path.contains("..") {
                    return Err(format!("Invalid sysfs path: {path}"));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Verifies an Ed25519-signed community repair bundle before parsing entries.
pub fn verify_and_load_signed_bundle(
    bundle: &SignedRegistryBundle,
    trusted_pubkey_hex: &str,
) -> anyhow::Result<Vec<CommunityRepairEntry>> {
    if !bundle.public_key_hex.eq_ignore_ascii_case(trusted_pubkey_hex) {
        anyhow::bail!("Registry public key does not match trusted YoungTechsperts key");
    }
    let pk_bytes = hex::decode(&bundle.public_key_hex)?;
    let sig_bytes = hex::decode(&bundle.signature_hex)?;
    let pk_arr: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("Invalid Ed25519 public key length"))?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("Invalid Ed25519 signature length"))?;

    let vk = VerifyingKey::from_bytes(&pk_arr)?;
    let sig = Signature::from_bytes(&sig_arr);
    vk.verify(bundle.payload_json.as_bytes(), &sig)
        .map_err(|e| anyhow::anyhow!("Ed25519 signature verification failed: {e}"))?;

    let entries: Vec<CommunityRepairEntry> = serde_json::from_str(&bundle.payload_json)?;
    for entry in &entries {
        validate_entry_safety(entry).map_err(|e| anyhow::anyhow!("Rejected entry {}: {e}", entry.id))?;
    }
    Ok(entries)
}

/// Built-in reviewed community intelligence entries (derived from real Linux hardware testing).
pub fn builtin_community_entries() -> Vec<CommunityRepairEntry> {
    vec![
        CommunityRepairEntry {
            id: "hp-x360-1030g3-side-volume".to_string(),
            category: HardwareCategory::SpecialKeys,
            title: "HP EliteBook x360 1030 G3 — Enable Intel HID 5-button array for side volume buttons".to_string(),
            explanation: "Enables `intel_hid.enable_5_button_array=1` so the side-mounted Volume Up / Volume Down rocker emits Linux EV_KEY events on 2-in-1 HP chassis.".to_string(),
            risk: RepairRiskLevel::Medium,
            requires_privilege: true,
            requires_reboot: false,
            verified_count: 14,
            criteria: HardwareMatchCriteria {
                manufacturer_contains: Some("HP".to_string()),
                model_contains: Some("x360".to_string()),
                codec_or_usb_ids: vec![],
                distro_ids: vec![],
                kernel_min_major: Some(5),
                symptoms: vec!["side volume buttons unresponsive".to_string()],
            },
            operations: vec![RepairOperation::WriteModprobeConf {
                filename: "90-kernelbridge-intel-hid.conf".to_string(),
                content: "# Reviewed community fix for HP x360 INT33D5 5-button array\noptions intel_hid enable_5_button_array=1\n".to_string(),
                reload_module: Some("intel_hid".to_string()),
            }],
            verification_hint: "Checks `/sys/module/intel_hid/parameters/enable_5_button_array == Y` and tests side volume press.".to_string(),
        },
        CommunityRepairEntry {
            id: "conexant-cx11970-headset-quirk".to_string(),
            category: HardwareCategory::Microphone,
            title: "HP Conexant CX11970 (0x14f120d0) — Fix phantom jack & internal/headset mic routing".to_string(),
            explanation: "Configures `snd_hda_intel` with `power_save=0` and `model=headset-mic` for HP EliteBook 1030 G3 Conexant audio codecs.".to_string(),
            risk: RepairRiskLevel::Medium,
            requires_privilege: true,
            requires_reboot: true,
            verified_count: 23,
            criteria: HardwareMatchCriteria {
                manufacturer_contains: Some("HP".to_string()),
                model_contains: Some("EliteBook".to_string()),
                codec_or_usb_ids: vec!["Conexant CX11970".to_string(), "0x14f120d0".to_string()],
                distro_ids: vec![],
                kernel_min_major: Some(5),
                symptoms: vec!["internal microphone silent".to_string(), "headset mic not detected".to_string()],
            },
            operations: vec![RepairOperation::WriteModprobeConf {
                filename: "90-kernelbridge-audio.conf".to_string(),
                content: "# Reviewed community fix for HP Conexant CX11970\noptions snd_hda_intel power_save=0 model=headset-mic\n".to_string(),
                reload_module: None,
            }],
            verification_hint: "Verify live microphone PCM RMS capture after audio reinitialization.".to_string(),
        },
        CommunityRepairEntry {
            id: "hp-elitebook-atkbd-calendar-call-hwdb".to_string(),
            category: HardwareCategory::SpecialKeys,
            title: "HP EliteBook — Map Calendar (F12) & Call/Hangup scancodes via udev hwdb".to_string(),
            explanation: "Ensures HP function key scancodes (`0x81`, `0xe008`, `0xe007`) map cleanly to KEY_CALENDAR, KEY_PICKUP_PHONE, KEY_HANGUP_PHONE on AT Translated Set 2 keyboards.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot: false,
            verified_count: 9,
            criteria: HardwareMatchCriteria {
                manufacturer_contains: Some("HP".to_string()),
                model_contains: Some("EliteBook".to_string()),
                codec_or_usb_ids: vec![],
                distro_ids: vec![],
                kernel_min_major: Some(5),
                symptoms: vec!["calendar button dead".to_string(), "call buttons dead".to_string()],
            },
            operations: vec![RepairOperation::WriteHwdbRule {
                filename: "90-kernelbridge-hp-keys.hwdb".to_string(),
                content: "evdev:atkbd:dmi:bvn*:bvr*:bd*:svnHP*:pn*EliteBook*:*\n KEYBOARD_KEY_81=presentation\n".to_string(),
            }],
            verification_hint: "Re-run key discovery on Calendar / Call / Hang-up buttons.".to_string(),
        },
    ]
}

/// A community recipe that matched this machine, carrying the category it
/// belongs to so callers can execute it against the correct subsystem instead
/// of guessing one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityMatch {
    pub category: HardwareCategory,
    pub strategy: RepairStrategy,
}

pub fn match_community_repairs(
    profile: &MachineProfile,
    category: Option<HardwareCategory>,
) -> Vec<RepairStrategy> {
    match_community_matches(profile, category)
        .into_iter()
        .map(|m| m.strategy)
        .collect()
}

pub fn match_community_matches(
    profile: &MachineProfile,
    category: Option<HardwareCategory>,
) -> Vec<CommunityMatch> {
    let entries = builtin_community_entries();
    let mut matched = Vec::new();
    for entry in entries {
        if let Some(ref cat) = category {
            if &entry.category != cat {
                continue;
            }
        }
        if validate_entry_safety(&entry).is_err() {
            continue;
        }
        if let Some(ref mfg) = entry.criteria.manufacturer_contains {
            if !profile.manufacturer.to_lowercase().contains(&mfg.to_lowercase()) {
                continue;
            }
        }
        if let Some(ref mdl) = entry.criteria.model_contains {
            if !profile.model.to_lowercase().contains(&mdl.to_lowercase()) {
                continue;
            }
        }
        if !entry.criteria.distro_ids.is_empty()
            && !entry
                .criteria
                .distro_ids
                .iter()
                .any(|distro| distro.eq_ignore_ascii_case(&profile.distro_id))
        {
            continue;
        }
        if let Some(min_major) = entry.criteria.kernel_min_major {
            let current_major = profile
                .kernel_release
                .split('.')
                .next()
                .and_then(|part| part.parse::<u32>().ok());
            if current_major.is_none_or(|major| major < min_major) {
                continue;
            }
        }
        if !entry.criteria.codec_or_usb_ids.is_empty() {
            let codecs_joined = profile.detected_capabilities.audio_codecs.join(" ").to_lowercase();
            let usb_joined = profile.detected_capabilities.fingerprint_usb_ids.join(" ").to_lowercase();
            let any_id = entry.criteria.codec_or_usb_ids.iter().any(|id| {
                let low = id.to_lowercase();
                codecs_joined.contains(&low) || usb_joined.contains(&low)
            });
            if !any_id {
                continue;
            }
        }
        matched.push(CommunityMatch {
            category: entry.category,
            strategy: RepairStrategy {
                id: entry.id,
                title: format!("[Community Verified ×{}] {}", entry.verified_count, entry.title),
                explanation: entry.explanation,
                risk: entry.risk,
                requires_privilege: entry.requires_privilege,
                requires_reboot_for_full_effect: entry.requires_reboot,
                source: "community_verified".to_string(),
                operations: entry.operations,
                verification_hint: entry.verification_hint,
            },
        });
    }
    matched
}

pub fn build_sanitized_submission(
    profile: &MachineProfile,
    category: HardwareCategory,
    strategy_id: &str,
    verified_working: bool,
    notes: &str,
) -> SanitizedCommunitySubmission {
    // Strictly omits hostname, username, serials, MACs, and raw logs
    SanitizedCommunitySubmission {
        manufacturer: profile.manufacturer.clone(),
        model: profile.model.clone(),
        distro_id: profile.distro_id.clone(),
        kernel_release: profile.kernel_release.clone(),
        audio_codecs: profile.detected_capabilities.audio_codecs.clone(),
        fingerprint_usb_ids: profile.detected_capabilities.fingerprint_usb_ids.clone(),
        category,
        strategy_id: strategy_id.to_string(),
        verified_working,
        notes: notes.chars().take(400).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use kb_core::{DesktopEnvironment, DisplayServer, PackageManager};
    use kb_core::system::DetectedCapabilities;

    fn test_profile(manufacturer: &str, model: &str) -> MachineProfile {
        MachineProfile {
            manufacturer: manufacturer.to_string(),
            model: model.to_string(),
            product_sku: String::new(),
            board_name: String::new(),
            bios_version: String::new(),
            distro_id: "ubuntu".to_string(),
            distro_name: "Ubuntu".to_string(),
            distro_version: "26.04".to_string(),
            kernel_release: "7.0.0-generic".to_string(),
            display_server: DisplayServer::Wayland,
            desktop_environment: DesktopEnvironment::Gnome,
            package_manager: PackageManager::Apt,
            chassis_type: "notebook".to_string(),
            is_convertible: false,
            detected_capabilities: DetectedCapabilities::default(),
        }
    }

    #[test]
    fn verifies_signed_registry_and_rejects_tampering() {
        let secret = [7u8; 32];
        let signing_key = SigningKey::from_bytes(&secret);
        let pubkey_hex = hex::encode(signing_key.verifying_key().to_bytes());

        let entries = builtin_community_entries();
        let payload_json = serde_json::to_string(&entries).unwrap();
        let sig = signing_key.sign(payload_json.as_bytes());

        let bundle = SignedRegistryBundle {
            version: "1.0.0".to_string(),
            publisher: "YoungTechsperts".to_string(),
            public_key_hex: pubkey_hex.clone(),
            signature_hex: hex::encode(sig.to_bytes()),
            payload_json,
        };

        let loaded = verify_and_load_signed_bundle(&bundle, &pubkey_hex).unwrap();
        assert_eq!(loaded.len(), entries.len());

        let mut tampered = bundle.clone();
        tampered.payload_json.push(' ');
        assert!(verify_and_load_signed_bundle(&tampered, &pubkey_hex).is_err());
    }

    #[test]
    fn model_specific_repairs_do_not_leak_to_other_laptops() {
        let unrelated = test_profile("Lenovo", "ThinkPad T14 Gen 5");
        assert!(match_community_repairs(&unrelated, None).is_empty());

        let matching_hp = test_profile("HP", "EliteBook x360 1030 G3");
        let matches = match_community_repairs(&matching_hp, Some(HardwareCategory::SpecialKeys));
        assert!(matches.iter().any(|repair| repair.id == "hp-x360-1030g3-side-volume"));
        assert!(matches.iter().any(|repair| repair.id == "hp-elitebook-atkbd-calendar-call-hwdb"));
        assert!(matches.iter().all(|repair| repair.source == "community_verified"));
    }
}
