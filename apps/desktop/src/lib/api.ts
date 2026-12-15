import { invoke } from "@tauri-apps/api/core";
import type {
  AudioMixerState,
  AutomatedScanReport,
  DiagnosisReport,
  DiscoveryOutcome,
  HardwareCategory,
  CommunityMatch,
  KernelRegressionFinding,
  KeyMappingConflict,
  KeyMappingRecord,
  KeyProfileRecord,
  MachineProfile,
  MicTestResult,
  PrivacyScreenStatus,
  RepairStrategy,
  RepairTransactionRecord,
  RepairTransactionResult,
  SpeakerTestResult,
  SmartRepairBatchResult,
  SmartRepairCandidate,
  SmartRepairPlan,
  SpecialKeyFamily,
  WifiProbeReport,
} from "./types";

export const api = {
  getMachineProfile: () => invoke<MachineProfile>("get_machine_profile"),
  diagnoseCategory: (params: {
    category: HardwareCategory;
    specialFamily?: SpecialKeyFamily;
    discoveredScancode?: string | null;
    discoveredDevice?: string | null;
  }) =>
    invoke<DiagnosisReport>("diagnose_category", {
      category: params.category,
      specialFamily: params.specialFamily ?? null,
      discoveredScancode: params.discoveredScancode ?? null,
      discoveredDevice: params.discoveredDevice ?? null,
    }),
  runAutomatedScan: () => invoke<AutomatedScanReport>("run_automated_scan"),
  planSmartRepairs: () => invoke<SmartRepairPlan>("plan_smart_repairs"),
  executeSmartRepairs: (selections: SmartRepairCandidate[]) =>
    invoke<SmartRepairBatchResult>("execute_smart_repairs", { selections }),
  wifiHealthReport: (deep: boolean) =>
    invoke<WifiProbeReport>("wifi_health_report", { deep }),
  applyRepairStrategy: (category: HardwareCategory, strategy: RepairStrategy) =>
    invoke<RepairTransactionResult>("apply_repair_strategy", { category, strategy }),
  rollbackRepairTransaction: (transactionId: string) =>
    invoke<string>("rollback_repair_transaction", { transactionId }),
  listRepairHistory: () => invoke<RepairTransactionRecord[]>("list_repair_history"),

  discoverSpecialButton: (timeoutMs: number, allowPrivileged: boolean) =>
    invoke<DiscoveryOutcome>("discover_special_button", { timeoutMs, allowPrivileged }),
  getSpecialKeyInventory: () => invoke<unknown>("get_special_key_inventory"),
  listKeyProfiles: () => invoke<KeyProfileRecord[]>("list_key_profiles"),
  createKeyProfile: (name: string, active: boolean) =>
    invoke<KeyProfileRecord>("create_key_profile", { name, active }),
  listKeyMappings: (profileId?: string) =>
    invoke<KeyMappingRecord[]>("list_key_mappings", { profileId: profileId ?? null }),
  saveKeyMapping: (mapping: KeyMappingRecord) =>
    invoke<KeyMappingRecord>("save_key_mapping", { mapping }),
  deleteKeyMapping: (id: string) => invoke<void>("delete_key_mapping", { id }),
  checkMappingConflicts: (profileId?: string) =>
    invoke<KeyMappingConflict[]>("check_mapping_conflicts", { profileId: profileId ?? null }),
  exportPersistentRemaps: (profileId?: string) =>
    invoke<{ config_path: string; systemd_unit_path: string; active_rule_count: number }>(
      "export_persistent_remaps",
      { profileId: profileId ?? null }
    ),
  testMappedAction: (actionKind: string, actionValue: string) =>
    invoke<string>("test_mapped_action", { actionKind, actionValue }),

  getAudioDetails: () => invoke<unknown>("get_audio_details"),
  sampleMicLive: (durationMs: number) =>
    invoke<MicTestResult>("sample_mic_live", { durationMs }),
  playSpeakerTone: (channel: "left" | "right" | "both") =>
    invoke<SpeakerTestResult>("play_speaker_tone", { channel }),
  audioMixerState: () => invoke<AudioMixerState>("audio_mixer_state"),
  audioSetNodeVolume: (nodeName: string, mediaClass: string, volumePct: number) =>
    invoke<void>("audio_set_node_volume", { nodeName, mediaClass, volumePct }),
  audioSetNodeMute: (nodeName: string, mediaClass: string, muted: boolean) =>
    invoke<void>("audio_set_node_mute", { nodeName, mediaClass, muted }),
  audioSetDefaultNode: (nodeName: string, mediaClass: string) =>
    invoke<void>("audio_set_default_node", { nodeName, mediaClass }),
  audioSetStreamVolume: (streamId: number, direction: string, volumePct: number) =>
    invoke<void>("audio_set_stream_volume", { streamId, direction, volumePct }),
  audioSetStreamMute: (streamId: number, direction: string, muted: boolean) =>
    invoke<void>("audio_set_stream_mute", { streamId, direction, muted }),

  getPrivacyScreenStatus: () => invoke<PrivacyScreenStatus>("get_privacy_screen_status"),
  togglePrivacyScreen: (enabled: boolean) =>
    invoke<PrivacyScreenStatus>("toggle_privacy_screen", { enabled }),
  fingerprintEnrollStep: (finger: string) =>
    invoke<string>("fingerprint_enroll_step", { finger }),
  fingerprintVerifyStep: () => invoke<string>("fingerprint_verify_step"),
  listKeyboardLeds: () => invoke<[string, number, number][]>("list_keyboard_leds"),
  setKeyboardLedBrightness: (ledName: string, value: number) =>
    invoke<string>("set_keyboard_led_brightness", { ledName, value }),

  detectRegressions: () => invoke<KernelRegressionFinding[]>("detect_regressions"),
  listCommunityMatches: (category?: HardwareCategory) =>
    invoke<CommunityMatch[]>("list_community_matches", { category: category ?? null }),
  buildCommunityExport: (
    category: HardwareCategory,
    strategyId: string,
    verifiedWorking: boolean,
    notes: string
  ) =>
    invoke<unknown>("build_community_export", {
      category,
      strategyId,
      verifiedWorking,
      notes,
    }),
};
