//! Smart Repair planning: turns raw diagnosis reports into ranked, evidence
//!-backed repair candidates without fabricating confidence scores.
//!
//! This layer deliberately wraps the existing per-category diagnosis engines.
//! It never applies anything itself; execution still goes through the
//! transactional orchestrator and the Polkit-gated `kernelbridge-repaird`.

use crate::repair::{DiagnosisReport, HardwareCategory, RepairOperation, RepairRiskLevel, RepairStrategy};
use serde::{Deserialize, Serialize};

/// Coarse subsystem identity used to prevent concurrent repairs from touching
/// the same hardware stack (e.g. two audio repairs racing each other).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subsystem {
    Audio,
    Input,
    Network,
    Bluetooth,
    Display,
    Biometrics,
    Camera,
    Power,
    Kernel,
}

impl Subsystem {
    pub fn as_str(&self) -> &'static str {
        match self {
            Subsystem::Audio => "audio",
            Subsystem::Input => "input",
            Subsystem::Network => "network",
            Subsystem::Bluetooth => "bluetooth",
            Subsystem::Display => "display",
            Subsystem::Biometrics => "biometrics",
            Subsystem::Camera => "camera",
            Subsystem::Power => "power",
            Subsystem::Kernel => "kernel",
        }
    }
}

pub fn subsystem_for_category(category: &HardwareCategory) -> Subsystem {
    match category {
        HardwareCategory::Microphone
        | HardwareCategory::Speakers
        | HardwareCategory::Headphones => Subsystem::Audio,
        HardwareCategory::SpecialKeys
        | HardwareCategory::Touchpad
        | HardwareCategory::Touchscreen
        | HardwareCategory::TabletMode
        | HardwareCategory::KeyboardBacklight => Subsystem::Input,
        HardwareCategory::Wifi => Subsystem::Network,
        HardwareCategory::Bluetooth => Subsystem::Bluetooth,
        HardwareCategory::PrivacyScreen
        | HardwareCategory::ScreenRotation
        | HardwareCategory::ExternalDisplay
        | HardwareCategory::Graphics => Subsystem::Display,
        HardwareCategory::Fingerprint | HardwareCategory::FacialRecognition => Subsystem::Biometrics,
        HardwareCategory::Webcam | HardwareCategory::UsbDock => Subsystem::Camera,
        HardwareCategory::PowerSuspend => Subsystem::Power,
    }
}

/// One selectable repair the Smart Repair workspace can offer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartRepairCandidate {
    pub id: String,
    pub category: HardwareCategory,
    pub subsystem: Subsystem,
    pub title: String,
    /// What the user observes (from the diagnosis problem summary).
    pub problem: String,
    /// What the diagnosis believes caused it (from the diagnosis root cause).
    pub likely_cause: String,
    /// Supporting diagnostic evidence lines gathered by the engine.
    pub evidence: Vec<String>,
    /// The typed strategy that will be executed if selected.
    pub strategy: RepairStrategy,
    /// Why this candidate sits where it does in the ranked list. Deliberately
    /// not a percentage.
    pub rank_basis: String,
    /// Factual side effects derived from the operation types and risk class.
    pub side_effects: Vec<String>,
    pub requires_privilege: bool,
    pub requires_restart: bool,
    pub may_interrupt_connectivity: bool,
    /// Human explanation of what the repair can and cannot verify.
    pub verification_note: String,
}

/// Rank diagnosis output into an ordered, deduplicated candidate list.
///
/// Ordering is deterministic and explained per candidate: lower risk first,
/// then repairs that do not need a reboot, then unprivileged repairs, then
/// repairs that will not bounce networking. There is intentionally no
/// fabricated confidence percentage anywhere in this module.
pub fn build_smart_candidates(reports: &[DiagnosisReport]) -> Vec<SmartRepairCandidate> {
    let mut candidates: Vec<SmartRepairCandidate> = Vec::new();
    // The UI keys its candidate list (and tracks selection) by `id`, so ids
    // must be unique across the whole plan — not just within one report.
    // Several categories share one diagnosis (microphone/speakers/headphones
    // all run the audio diagnosis), which emits the same strategy ids at the
    // same index; `strategy#idx` alone therefore collided and crashed the
    // Smart Repair workspace with Svelte's `each_key_duplicate` error.
    let mut id_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for report in reports {
        if report.healthy && report.strategies.is_empty() {
            continue;
        }
        let subsystem = subsystem_for_category(&report.category);
        for (idx, strategy) in report.strategies.iter().enumerate() {
            let base_id = format!("{:?}:{}#{}", report.category, strategy.id, idx);
            let occurrence = id_counts.entry(base_id.clone()).or_insert(0);
            let id = if *occurrence == 0 {
                base_id
            } else {
                format!("{}~{}", base_id, occurrence)
            };
            *occurrence += 1;
            candidates.push(SmartRepairCandidate {
                id,
                category: report.category.clone(),
                subsystem,
                title: strategy.title.clone(),
                problem: report.problem_summary.clone(),
                likely_cause: report.root_cause.clone(),
                evidence: report
                    .steps
                    .iter()
                    .map(|s| format!("{}: {} ({})", s.layer, s.summary, s.status))
                    .collect(),
                strategy: strategy.clone(),
                rank_basis: rank_basis(strategy, subsystem),
                side_effects: side_effects(strategy, subsystem),
                requires_privilege: strategy.requires_privilege,
                requires_restart: strategy.requires_reboot_for_full_effect,
                may_interrupt_connectivity: matches!(subsystem, Subsystem::Network | Subsystem::Bluetooth),
                verification_note: strategy.verification_hint.clone(),
            });
        }
    }

    candidates.sort_by(|a, b| {
        rank_key(a)
            .cmp(&rank_key(b))
            .then_with(|| format!("{:?}", a.category).cmp(&format!("{:?}", b.category)))
            .then_with(|| a.id.cmp(&b.id))
    });
    candidates
}

fn rank_key(candidate: &SmartRepairCandidate) -> (u8, u8, u8, u8) {
    let risk = match candidate.strategy.risk {
        RepairRiskLevel::Low => 0u8,
        RepairRiskLevel::Medium => 1,
        RepairRiskLevel::SensitiveAuthOrKernel => 2,
    };
    let restart = u8::from(candidate.requires_restart);
    let privilege = u8::from(candidate.requires_privilege);
    let connectivity = u8::from(candidate.may_interrupt_connectivity);
    (risk, restart, privilege, connectivity)
}

fn rank_basis(strategy: &RepairStrategy, subsystem: Subsystem) -> String {
    let mut parts = Vec::new();
    match strategy.risk {
        RepairRiskLevel::Low => parts.push("low risk".to_string()),
        RepairRiskLevel::Medium => parts.push("medium risk".to_string()),
        RepairRiskLevel::SensitiveAuthOrKernel => parts.push("sensitive (auth/kernel) risk".to_string()),
    };
    if strategy.requires_reboot_for_full_effect {
        parts.push("restart required".to_string());
    } else {
        parts.push("no restart".to_string());
    }
    if strategy.requires_privilege {
        parts.push("needs authorization".to_string());
    } else {
        parts.push("no privilege".to_string());
    }
    if matches!(subsystem, Subsystem::Network | Subsystem::Bluetooth) {
        parts.push("may interrupt connectivity".to_string());
    }
    parts.join(" · ")
}

fn side_effects(strategy: &RepairStrategy, subsystem: Subsystem) -> Vec<String> {
    let mut effects = Vec::new();
    let touches_modprobe = strategy
        .operations
        .iter()
        .any(|op| matches!(op, RepairOperation::WriteModprobeConf { .. }));
    let restarts_service = strategy.operations.iter().any(|op| {
        matches!(
            op,
            RepairOperation::RestartSystemService { .. } | RepairOperation::RestartUserService { .. }
        )
    });
    let rfkill = strategy
        .operations
        .iter()
        .any(|op| matches!(op, RepairOperation::RfkillUnblock { .. }));

    if touches_modprobe {
        effects.push(
            "Writes a backed-up /etc/modprobe.d rule; takes full effect after reboot or module reload."
                .to_string(),
        );
    }
    if restarts_service {
        effects.push("Restarts a system or user service; short interruption of that subsystem.".to_string());
    }
    if rfkill {
        effects.push("Clears an rfkill block; radios become active again.".to_string());
    }
    if matches!(subsystem, Subsystem::Network | Subsystem::Bluetooth) {
        effects.push("Connectivity on this adapter may drop while the repair is applied and verified.".to_string());
    }
    if strategy.risk == RepairRiskLevel::SensitiveAuthOrKernel {
        effects.push(
            "Touches kernel module configuration; review the change before authorizing Polkit.".to_string(),
        );
    }
    effects
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repair::{DiagnosticStep, RepairRiskLevel};

    fn report(category: HardwareCategory, healthy: bool, risk: RepairRiskLevel, reboot: bool, privilege: bool) -> DiagnosisReport {
        DiagnosisReport {
            category,
            healthy,
            problem_summary: "problem".to_string(),
            root_cause: "cause".to_string(),
            steps: vec![DiagnosticStep {
                layer: "layer".to_string(),
                status: "warning".to_string(),
                summary: "evidence".to_string(),
                evidence: "raw".to_string(),
            }],
            strategies: vec![RepairStrategy {
                id: "test_strategy".to_string(),
                title: "Test strategy".to_string(),
                explanation: "expl".to_string(),
                risk,
                requires_privilege: privilege,
                requires_reboot_for_full_effect: reboot,
                source: "built_in".to_string(),
                operations: vec![RepairOperation::RfkillUnblock {
                    target: "wifi".to_string(),
                }],
                verification_hint: "hint".to_string(),
            }],
            hardware_gap_explanation: None,
        }
    }

    #[test]
    fn low_risk_no_restart_ranks_first() {
        let reports = vec![
            report(HardwareCategory::Wifi, false, RepairRiskLevel::Medium, true, true),
            report(HardwareCategory::Microphone, false, RepairRiskLevel::Low, false, false),
        ];
        let ranked = build_smart_candidates(&reports);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].category, HardwareCategory::Microphone);
        assert!(ranked[0].rank_basis.contains("low risk"));
        assert!(!ranked[0].may_interrupt_connectivity);
    }

    #[test]
    fn healthy_reports_without_strategies_are_dropped() {
        let mut healthy = report(HardwareCategory::Speakers, true, RepairRiskLevel::Low, false, false);
        healthy.strategies.clear();
        assert!(build_smart_candidates(&[healthy]).is_empty());
        // Healthy but tunable links still surface their strategy.
        let tunable = report(HardwareCategory::Speakers, true, RepairRiskLevel::Low, false, false);
        assert_eq!(build_smart_candidates(&[tunable]).len(), 1);
    }

    /// Regression test: microphone/speakers/headphones share the audio
    /// diagnosis, so the same strategy id at the same index appears under
    /// several categories. Their candidate ids must still be unique, or the
    /// UI's keyed list throws `each_key_duplicate` and Smart Repair can never
    /// render (retrying re-renders the same duplicates).
    #[test]
    fn candidate_ids_unique_when_categories_share_strategies() {
        let reports = vec![
            report(HardwareCategory::Microphone, false, RepairRiskLevel::Low, false, false),
            report(HardwareCategory::Speakers, false, RepairRiskLevel::Low, false, false),
            report(HardwareCategory::Headphones, false, RepairRiskLevel::Low, false, false),
            // Even a wholly duplicated report must not reuse an id.
            report(HardwareCategory::Microphone, false, RepairRiskLevel::Low, false, false),
        ];
        let ranked = build_smart_candidates(&reports);
        assert_eq!(ranked.len(), 4);
        let unique: std::collections::HashSet<&str> = ranked.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(unique.len(), ranked.len(), "duplicate candidate ids: {:?}", ranked.iter().map(|c| &c.id).collect::<Vec<_>>());
    }

    #[test]
    fn connectivity_subsystems_are_flagged() {
        let wifi = subsystem_for_category(&HardwareCategory::Wifi);
        let bt = subsystem_for_category(&HardwareCategory::Bluetooth);
        let audio = subsystem_for_category(&HardwareCategory::Microphone);
        assert_eq!(wifi, Subsystem::Network);
        assert_eq!(bt, Subsystem::Bluetooth);
        assert_eq!(audio, Subsystem::Audio);
    }

    #[test]
    fn side_effects_mention_connectivity_for_wifi() {
        let reports = vec![report(HardwareCategory::Wifi, false, RepairRiskLevel::Low, false, true)];
        let ranked = build_smart_candidates(&reports);
        assert!(ranked[0]
            .side_effects
            .iter()
            .any(|e| e.contains("Connectivity")));
    }

    /// The UI echoes each candidate back verbatim when the user applies a
    /// selection, so the IPC payload must survive a full round-trip. A
    /// serialize-only struct deserializes as an error and the Apply button
    /// fails with "invalid args" instead of repairing anything.
    #[test]
    fn candidate_payload_round_trips_through_serde() {
        let reports = vec![report(
            HardwareCategory::Wifi,
            false,
            RepairRiskLevel::SensitiveAuthOrKernel,
            true,
            true,
        )];
        let ranked = build_smart_candidates(&reports);
        let payload = serde_json::to_string(&ranked).expect("candidates serialize");
        let echoed: Vec<SmartRepairCandidate> =
            serde_json::from_str(&payload).expect("candidates deserialize");
        assert_eq!(echoed.len(), ranked.len());
        assert_eq!(echoed[0].id, ranked[0].id);
        assert_eq!(echoed[0].category, ranked[0].category);
        assert_eq!(echoed[0].subsystem, ranked[0].subsystem);
        assert_eq!(echoed[0].strategy.id, ranked[0].strategy.id);
        assert_eq!(echoed[0].strategy.operations.len(), ranked[0].strategy.operations.len());
        assert_eq!(echoed[0].requires_privilege, ranked[0].requires_privilege);
    }
}
