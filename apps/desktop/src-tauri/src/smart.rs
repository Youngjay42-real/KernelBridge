//! Smart Repair orchestration: shared diagnosis collection, ranked planning,
//! and locked, sequential batch execution on top of the existing transactional
//! repair path. Nothing here bypasses `execute_repair_transaction` or Polkit.

use crate::orchestrator::{diagnose_with_registry, execute_repair_transaction};
use kb_core::{
    build_smart_candidates, subsystem_for_category, DiagnosisReport, HardwareCategory,
    KnowledgeStore, MachineProfile, SmartRepairCandidate,
};
use serde::Serialize;
use std::sync::Arc;
use tauri::AppHandle;
use uuid::Uuid;

pub const SCAN_CATEGORIES: [HardwareCategory; 13] = [
    HardwareCategory::SpecialKeys,
    HardwareCategory::Microphone,
    HardwareCategory::Speakers,
    HardwareCategory::Headphones,
    HardwareCategory::PrivacyScreen,
    HardwareCategory::Fingerprint,
    HardwareCategory::FacialRecognition,
    HardwareCategory::Wifi,
    HardwareCategory::Bluetooth,
    HardwareCategory::KeyboardBacklight,
    HardwareCategory::PowerSuspend,
    HardwareCategory::ScreenRotation,
    HardwareCategory::TabletMode,
];

pub fn collect_all_diagnoses(profile: &MachineProfile) -> Vec<DiagnosisReport> {
    SCAN_CATEGORIES
        .iter()
        .map(|cat| diagnose_with_registry(profile, cat.clone(), None, None, None))
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct SmartRepairPlan {
    pub candidates: Vec<SmartRepairCandidate>,
    pub healthy_categories: Vec<String>,
    pub hardware_gaps: Vec<HardwareGapNote>,
    pub machine: MachineSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct HardwareGapNote {
    pub category: HardwareCategory,
    pub explanation: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MachineSummary {
    pub model: String,
    pub distro: String,
    pub kernel: String,
    pub desktop: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SmartRepairItemResult {
    pub candidate_id: String,
    pub subsystem: String,
    pub strategy_id: String,
    pub title: String,
    pub applied: bool,
    pub verified: bool,
    pub rolled_back: bool,
    pub requires_reboot: bool,
    pub message: String,
    pub transaction_id: Option<String>,
    /// True when the subsystem was locked by another live transaction and the
    /// candidate was skipped rather than partially applied.
    pub skipped_lock_conflict: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SmartRepairBatchResult {
    pub results: Vec<SmartRepairItemResult>,
    pub applied_count: usize,
    pub verified_count: usize,
    pub failed_count: usize,
    pub skipped_count: usize,
}

pub fn plan_smart_repairs(profile: &MachineProfile) -> SmartRepairPlan {
    let reports = collect_all_diagnoses(profile);
    let candidates = build_smart_candidates(&reports);

    let healthy_categories = reports
        .iter()
        .filter(|r| r.healthy)
        .map(|r| format!("{:?}", r.category))
        .collect();

    let hardware_gaps = reports
        .iter()
        .filter_map(|r| {
            r.hardware_gap_explanation
                .clone()
                .map(|explanation| HardwareGapNote {
                    category: r.category.clone(),
                    explanation,
                })
        })
        .collect();

    SmartRepairPlan {
        candidates,
        healthy_categories,
        hardware_gaps,
        machine: MachineSummary {
            model: format!("{} {}", profile.manufacturer, profile.model),
            distro: format!("{} {}", profile.distro_name, profile.distro_version),
            kernel: profile.kernel_release.clone(),
            desktop: match &profile.desktop_environment {
                kb_core::DesktopEnvironment::Hyprland => "Hyprland".to_string(),
                kb_core::DesktopEnvironment::Gnome => "GNOME".to_string(),
                kb_core::DesktopEnvironment::KdePlasma => "KDE Plasma".to_string(),
                kb_core::DesktopEnvironment::Sway => "Sway".to_string(),
                kb_core::DesktopEnvironment::Xfce => "XFCE".to_string(),
                kb_core::DesktopEnvironment::Cinnamon => "Cinnamon".to_string(),
                kb_core::DesktopEnvironment::Other(name) => name.clone(),
            },
        },
    }
}

/// Execute the selected candidates sequentially. Each one acquires an
/// exclusive subsystem lock first; a conflict skips that candidate instead of
/// racing, and every applied repair goes through the normal backup/rollback
/// transaction path.
pub fn execute_smart_repairs(
    app: &AppHandle,
    store: &Arc<KnowledgeStore>,
    selections: &[SmartRepairCandidate],
) -> Result<SmartRepairBatchResult, String> {
    let mut results: Vec<SmartRepairItemResult> = Vec::new();

    for candidate in selections {
        let subsystem = subsystem_for_category(&candidate.category);
        let lock_id = Uuid::new_v4().to_string();

        if let Err(e) = store.acquire_subsystem_lock(subsystem.as_str(), &lock_id) {
            results.push(SmartRepairItemResult {
                candidate_id: candidate.id.clone(),
                subsystem: subsystem.as_str().to_string(),
                strategy_id: candidate.strategy.id.clone(),
                title: candidate.title.clone(),
                applied: false,
                verified: false,
                rolled_back: false,
                requires_reboot: candidate.strategy.requires_reboot_for_full_effect,
                message: format!("Skipped: {e}"),
                transaction_id: None,
                skipped_lock_conflict: true,
            });
            continue;
        }

        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            execute_repair_transaction(app, store, candidate.category.clone(), candidate.strategy.clone())
        }));

        let _ = store.release_subsystem_lock(subsystem.as_str(), &lock_id);

        match outcome {
            Ok(tx) => results.push(SmartRepairItemResult {
                candidate_id: candidate.id.clone(),
                subsystem: subsystem.as_str().to_string(),
                strategy_id: candidate.strategy.id.clone(),
                title: candidate.title.clone(),
                applied: tx.applied,
                verified: tx.verified,
                rolled_back: tx.rolled_back,
                requires_reboot: tx.requires_reboot,
                message: tx.message,
                transaction_id: Some(tx.transaction_id),
                skipped_lock_conflict: false,
            }),
            Err(_) => {
                // The transaction path never panics by design; if the thread
                // still unwound, the lock was released above and the failure
                // is recorded honestly instead of silently swallowed.
                results.push(SmartRepairItemResult {
                    candidate_id: candidate.id.clone(),
                    subsystem: subsystem.as_str().to_string(),
                    strategy_id: candidate.strategy.id.clone(),
                    title: candidate.title.clone(),
                    applied: false,
                    verified: false,
                    rolled_back: false,
                    requires_reboot: candidate.strategy.requires_reboot_for_full_effect,
                    message: "Repair execution failed unexpectedly; no verification was claimed."
                        .to_string(),
                    transaction_id: None,
                    skipped_lock_conflict: false,
                });
            }
        }
    }

    let applied_count = results.iter().filter(|r| r.applied).count();
    let verified_count = results.iter().filter(|r| r.verified).count();
    let failed_count = results
        .iter()
        .filter(|r| !r.applied && !r.skipped_lock_conflict)
        .count();
    let skipped_count = results.iter().filter(|r| r.skipped_lock_conflict).count();

    Ok(SmartRepairBatchResult {
        results,
        applied_count,
        verified_count,
        failed_count,
        skipped_count,
    })
}
