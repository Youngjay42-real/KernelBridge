mod orchestrator;
mod smart;

use chrono::Utc;
use kb_audio::{
    get_mixer_state, inspect_alsa_hardware, inspect_pipewire, play_speaker_test_tone,
    sample_microphone_live, set_default_node, set_node_mute, set_node_volume, set_stream_mute,
    set_stream_volume, AlsaCardInfo, AudioMixerState, MicTestResult, PipeWireSnapshot,
    SpeakerTestResult,
};
use kb_core::regression::capture_current_snapshot;
use kb_core::{
    detect_kernel_regressions, detect_machine_profile, DiagnosisReport, HardwareCategory,
    KernelRegressionFinding, KeyMappingRecord, KeyProfileRecord, KnowledgeStore, MachineProfile,
    RepairStrategy, RepairTransactionRecord, RepairTransactionResult, SmartRepairCandidate,
};
use kb_hardware::{
    get_privacy_screen_state, list_kbd_backlight_leds, probe_wifi_health,
    run_fprintd_enroll_step, run_fprintd_verify, set_kbd_backlight_brightness,
    set_privacy_screen_state, PrivacyScreenStatus, WifiProbeReport,
};
use kb_input::diagnosis::collect_special_key_inventory;
use kb_input::remapper::{execute_mapped_action, KeyMappingConflict, RemapConfigBundle};
use kb_input::{
    detect_mapping_conflicts, discover_button_press, export_remap_rules_and_service,
    DiscoveryOutcome, SpecialKeyFamily, SpecialKeyInventory,
};
use kb_registry::{
    build_sanitized_submission, match_community_matches, CommunityMatch,
    SanitizedCommunitySubmission,
};
use orchestrator::{
    diagnose_with_registry, execute_repair_transaction, rollback_transaction_by_id,
};
use serde::Serialize;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

pub struct AppState {
    pub store: Arc<KnowledgeStore>,
}

#[derive(Serialize)]
pub struct AudioFullDetails {
    pub alsa_cards: Vec<AlsaCardInfo>,
    pub pipewire: PipeWireSnapshot,
}

#[derive(Serialize)]
pub struct AutomatedScanReport {
    pub profile: MachineProfile,
    /// Every real diagnosis from the scan, healthy or not. The UI must not
    /// treat absence from `issues` as proof of health.
    pub diagnostics: Vec<DiagnosisReport>,
    /// Kept for compatibility with existing views: only abnormal/actionable
    /// reports.
    pub issues: Vec<DiagnosisReport>,
    pub regressions: Vec<KernelRegressionFinding>,
    pub smart_candidates: Vec<SmartRepairCandidate>,
    pub scanned_at: String,
}

#[tauri::command]
fn get_machine_profile() -> MachineProfile {
    detect_machine_profile()
}

#[tauri::command]
fn diagnose_category(
    category: HardwareCategory,
    special_family: Option<SpecialKeyFamily>,
    discovered_scancode: Option<String>,
    discovered_device: Option<String>,
) -> DiagnosisReport {
    let profile = detect_machine_profile();
    diagnose_with_registry(
        &profile,
        category,
        special_family,
        discovered_scancode.as_deref(),
        discovered_device.as_deref(),
    )
}

#[tauri::command]
fn run_automated_scan(state: State<'_, AppState>) -> AutomatedScanReport {
    let profile = detect_machine_profile();
    let diagnostics = smart::collect_all_diagnoses(&profile);
    let mut issues = Vec::new();
    let mut healthy_cats = Vec::new();

    for diag in &diagnostics {
        if diag.healthy {
            healthy_cats.push(format!("{:?}", diag.category));
        }
        if !diag.healthy || !diag.strategies.is_empty() || diag.hardware_gap_explanation.is_some() {
            issues.push(diag.clone());
        }
    }

    let _ = capture_current_snapshot(&state.store, &profile, healthy_cats);
    let regressions = detect_kernel_regressions(&state.store, &profile);
    let smart_candidates = kb_core::build_smart_candidates(&diagnostics);

    AutomatedScanReport {
        profile,
        diagnostics,
        issues,
        regressions,
        smart_candidates,
        scanned_at: Utc::now().to_rfc3339(),
    }
}

#[tauri::command]
async fn plan_smart_repairs(app: AppHandle) -> Result<smart::SmartRepairPlan, String> {
    // Diagnosing 13 subsystems takes seconds; keep it off the main thread so the
    // window stays responsive while the plan is built. Each subsystem emits a
    // progress event the UI shows as a real stage-by-stage bar.
    tokio::task::spawn_blocking(move || {
        let profile = detect_machine_profile();
        smart::plan_smart_repairs_with_progress(&app, &profile)
    })
    .await
    .map_err(|e| format!("Smart repair planning failed: {e}"))
}

#[tauri::command]
async fn execute_smart_repairs(
    app: AppHandle,
    state: State<'_, AppState>,
    selections: Vec<SmartRepairCandidate>,
) -> Result<smart::SmartRepairBatchResult, String> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || smart::execute_smart_repairs(&app, &store, &selections))
        .await
        .map_err(|e| format!("Smart repair task error: {e}"))?
}

#[tauri::command]
async fn wifi_health_report(
    state: State<'_, AppState>,
    deep: bool,
) -> Result<WifiProbeReport, String> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || {
        probe_wifi_health(&store, deep).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Wi-Fi probe task error: {e}"))?
}

#[tauri::command]
async fn apply_repair_strategy(
    app: AppHandle,
    state: State<'_, AppState>,
    category: HardwareCategory,
    strategy: RepairStrategy,
) -> Result<RepairTransactionResult, String> {
    let store = state.store.clone();
    tokio::task::spawn_blocking(move || {
        execute_repair_transaction(&app, &store, category, strategy)
    })
    .await
    .map_err(|e| format!("Task panicked: {e}"))
}

#[tauri::command]
fn rollback_repair_transaction(
    state: State<'_, AppState>,
    transaction_id: String,
) -> Result<String, String> {
    rollback_transaction_by_id(&state.store, &transaction_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_repair_history(state: State<'_, AppState>) -> Result<Vec<RepairTransactionRecord>, String> {
    state.store.list_transactions(40).map_err(|e| e.to_string())
}

#[tauri::command]
async fn discover_special_button(
    timeout_ms: u64,
    allow_privileged: bool,
) -> Result<DiscoveryOutcome, String> {
    tokio::task::spawn_blocking(move || discover_button_press(timeout_ms, allow_privileged))
        .await
        .map_err(|e| format!("Discovery task error: {e}"))
}

#[tauri::command]
fn get_special_key_inventory() -> SpecialKeyInventory {
    let profile = detect_machine_profile();
    collect_special_key_inventory(&profile)
}

#[tauri::command]
fn list_key_profiles(state: State<'_, AppState>) -> Result<Vec<KeyProfileRecord>, String> {
    state.store.list_key_profiles().map_err(|e| e.to_string())
}

#[tauri::command]
fn create_key_profile(
    state: State<'_, AppState>,
    name: String,
    active: bool,
) -> Result<KeyProfileRecord, String> {
    let id = Uuid::new_v4().to_string();
    state
        .store
        .upsert_key_profile(&id, &name, active)
        .map_err(|e| e.to_string())?;
    Ok(KeyProfileRecord {
        id,
        name,
        active,
        created_at: Utc::now().to_rfc3339(),
    })
}

#[tauri::command]
fn list_key_mappings(
    state: State<'_, AppState>,
    profile_id: Option<String>,
) -> Result<Vec<KeyMappingRecord>, String> {
    state
        .store
        .list_key_mappings(profile_id.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_key_mapping(
    state: State<'_, AppState>,
    mut mapping: KeyMappingRecord,
) -> Result<KeyMappingRecord, String> {
    if mapping.id.is_empty() {
        mapping.id = Uuid::new_v4().to_string();
    }
    mapping.updated_at = Utc::now().to_rfc3339();
    state
        .store
        .upsert_key_mapping(&mapping)
        .map_err(|e| e.to_string())?;
    Ok(mapping)
}

#[tauri::command]
fn delete_key_mapping(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .store
        .delete_key_mapping(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn check_mapping_conflicts(
    state: State<'_, AppState>,
    profile_id: Option<String>,
) -> Result<Vec<KeyMappingConflict>, String> {
    let rules = state
        .store
        .list_key_mappings(profile_id.as_deref())
        .map_err(|e| e.to_string())?;
    Ok(detect_mapping_conflicts(&rules))
}

#[tauri::command]
fn export_persistent_remaps(
    state: State<'_, AppState>,
    profile_id: Option<String>,
) -> Result<RemapConfigBundle, String> {
    let rules = state
        .store
        .list_key_mappings(profile_id.as_deref())
        .map_err(|e| e.to_string())?;
    export_remap_rules_and_service(&rules).map_err(|e| e.to_string())
}

#[tauri::command]
fn test_mapped_action(action_kind: String, action_value: String) -> Result<String, String> {
    execute_mapped_action(&action_kind, &action_value).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_audio_details() -> AudioFullDetails {
    AudioFullDetails {
        alsa_cards: inspect_alsa_hardware(),
        pipewire: inspect_pipewire(),
    }
}

#[tauri::command]
async fn sample_mic_live(duration_ms: u64) -> Result<MicTestResult, String> {
    tokio::task::spawn_blocking(move || sample_microphone_live(duration_ms))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn play_speaker_tone(channel: String) -> Result<SpeakerTestResult, String> {
    tokio::task::spawn_blocking(move || play_speaker_test_tone(&channel))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn audio_mixer_state() -> AudioMixerState {
    get_mixer_state()
}

#[tauri::command]
fn audio_set_node_volume(
    node_name: String,
    media_class: String,
    volume_pct: u8,
) -> Result<(), String> {
    set_node_volume(&node_name, &media_class, volume_pct).map_err(|e| e.to_string())
}

#[tauri::command]
fn audio_set_node_mute(node_name: String, media_class: String, muted: bool) -> Result<(), String> {
    set_node_mute(&node_name, &media_class, muted).map_err(|e| e.to_string())
}

#[tauri::command]
fn audio_set_default_node(node_name: String, media_class: String) -> Result<(), String> {
    set_default_node(&node_name, &media_class).map_err(|e| e.to_string())
}

#[tauri::command]
fn audio_set_stream_volume(
    stream_id: u64,
    direction: String,
    volume_pct: u8,
) -> Result<(), String> {
    set_stream_volume(stream_id, &direction, volume_pct).map_err(|e| e.to_string())
}

#[tauri::command]
fn audio_set_stream_mute(stream_id: u64, direction: String, muted: bool) -> Result<(), String> {
    set_stream_mute(stream_id, &direction, muted).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_privacy_screen_status() -> PrivacyScreenStatus {
    get_privacy_screen_state()
}

#[tauri::command]
fn toggle_privacy_screen(enabled: bool) -> Result<PrivacyScreenStatus, String> {
    set_privacy_screen_state(enabled).map_err(|e| e.to_string())
}

#[tauri::command]
async fn fingerprint_enroll_step(finger: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || run_fprintd_enroll_step(&finger))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fingerprint_verify_step() -> Result<String, String> {
    tokio::task::spawn_blocking(run_fprintd_verify)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_keyboard_leds() -> Vec<(String, u32, u32)> {
    list_kbd_backlight_leds()
}

#[tauri::command]
fn set_keyboard_led_brightness(led_name: String, value: u32) -> Result<String, String> {
    set_kbd_backlight_brightness(&led_name, value).map_err(|e| e.to_string())
}

#[tauri::command]
fn detect_regressions(state: State<'_, AppState>) -> Vec<KernelRegressionFinding> {
    let profile = detect_machine_profile();
    detect_kernel_regressions(&state.store, &profile)
}

#[tauri::command]
fn list_community_matches(category: Option<HardwareCategory>) -> Vec<CommunityMatch> {
    let profile = detect_machine_profile();
    match_community_matches(&profile, category)
}

#[tauri::command]
fn build_community_export(
    category: HardwareCategory,
    strategy_id: String,
    verified_working: bool,
    notes: String,
) -> SanitizedCommunitySubmission {
    let profile = detect_machine_profile();
    build_sanitized_submission(&profile, category, &strategy_id, verified_working, &notes)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "kernelbridge=info".into()),
        )
        .init();

    let store = Arc::new(
        KnowledgeStore::open_default().expect("Failed to initialize KernelBridge SQLite database"),
    );

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState { store })
        .setup(|app| {
            let open_item = MenuItem::with_id(
                app,
                "open",
                "Open KernelBridge Workshop",
                true,
                None::<&str>,
            )?;
            let mixer_item =
                MenuItem::with_id(app, "mixer", "Open Audio Mixer", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_item, &mixer_item, &quit_item])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .tooltip("KernelBridge — Hardware Repair & Audio Mixer")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "mixer" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                            let _ = win.emit("navigate-view", "audio_mixer");
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_machine_profile,
            diagnose_category,
            run_automated_scan,
            plan_smart_repairs,
            execute_smart_repairs,
            wifi_health_report,
            apply_repair_strategy,
            rollback_repair_transaction,
            list_repair_history,
            discover_special_button,
            get_special_key_inventory,
            list_key_profiles,
            create_key_profile,
            list_key_mappings,
            save_key_mapping,
            delete_key_mapping,
            check_mapping_conflicts,
            export_persistent_remaps,
            test_mapped_action,
            get_audio_details,
            sample_mic_live,
            play_speaker_tone,
            audio_mixer_state,
            audio_set_node_volume,
            audio_set_node_mute,
            audio_set_default_node,
            audio_set_stream_volume,
            audio_set_stream_mute,
            get_privacy_screen_status,
            toggle_privacy_screen,
            fingerprint_enroll_step,
            fingerprint_verify_step,
            list_keyboard_leds,
            set_keyboard_led_brightness,
            detect_regressions,
            list_community_matches,
            build_community_export,
        ])
        .run(tauri::generate_context!())
        .expect("error while running KernelBridge desktop application");
}
