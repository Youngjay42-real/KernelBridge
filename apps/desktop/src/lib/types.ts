export type HardwareCategory =
  | "special_keys"
  | "microphone"
  | "speakers"
  | "headphones"
  | "privacy_screen"
  | "fingerprint"
  | "facial_recognition"
  | "wifi"
  | "bluetooth"
  | "touchscreen"
  | "touchpad"
  | "keyboard_backlight"
  | "screen_rotation"
  | "tablet_mode"
  | "external_display"
  | "webcam"
  | "power_suspend"
  | "graphics"
  | "usb_dock";

export type SpecialKeyFamily =
  | "side_volume"
  | "privacy_screen"
  | "calendar"
  | "answer_call"
  | "hang_up"
  | "external_monitor"
  | "mic_mute"
  | "keyboard_light"
  | "brightness"
  | "touchpad_toggle"
  | "media_controls"
  | "convertible_controls"
  | "programmable"
  | "all_special_keys";

export interface MachineProfile {
  manufacturer: string;
  model: string;
  product_sku: string;
  board_name: string;
  bios_version: string;
  distro_id: string;
  distro_name: string;
  distro_version: string;
  kernel_release: string;
  display_server: string;
  desktop_environment: string | Record<string, string>;
  package_manager: string;
  chassis_type: string;
  is_convertible: boolean;
  detected_capabilities: {
    has_touchscreen: boolean;
    has_touchpad: boolean;
    has_tablet_switch: boolean;
    has_fingerprint_usb: boolean;
    fingerprint_usb_ids: string[];
    has_webcam: boolean;
    has_ir_camera_candidate: boolean;
    has_privacy_screen_drm: boolean;
    has_kbd_backlight: boolean;
    has_wifi: boolean;
    has_bluetooth: boolean;
    audio_codecs: string[];
  };
}

export interface DiagnosticStep {
  layer: string;
  status: string;
  summary: string;
  evidence: string;
}

export interface RepairStrategy {
  id: string;
  title: string;
  explanation: string;
  risk: "low" | "medium" | "sensitive_auth_or_kernel";
  requires_privilege: boolean;
  requires_reboot_for_full_effect: boolean;
  source: string;
  operations: unknown[];
  verification_hint: string;
}

export interface CommunityMatch {
  category: HardwareCategory;
  strategy: RepairStrategy;
}

export interface DiagnosisReport {
  category: HardwareCategory;
  healthy: boolean;
  problem_summary: string;
  root_cause: string;
  steps: DiagnosticStep[];
  strategies: RepairStrategy[];
  hardware_gap_explanation?: string | null;
}

export interface RepairTransactionResult {
  transaction_id: string;
  strategy_id: string;
  strategy_title: string;
  applied: boolean;
  verified: boolean;
  rolled_back: boolean;
  requires_reboot: boolean;
  message: string;
  backup_paths: string[];
  verification?: {
    passed: boolean;
    summary: string;
    details: string;
  } | null;
}

export interface DiscoveredButtonEvent {
  device_path: string;
  device_name: string;
  phys: string;
  bustype: string;
  vendor: string;
  product: string;
  event_type: string;
  keycode_num: number;
  keycode_name: string;
  scancode_hex?: string | null;
  value: number;
  diagnosis_hint: string;
}

export interface DiscoveryOutcome {
  captured: boolean;
  method: string;
  events: DiscoveredButtonEvent[];
  summary: string;
  actionable_next_step: string;
}

export interface KeyProfileRecord {
  id: string;
  name: string;
  active: boolean;
  created_at: string;
}

export interface KeyMappingRecord {
  id: string;
  profile_id: string;
  button_label: string;
  source_device_match: string;
  source_scancode?: string | null;
  source_keycode: string;
  trigger_mode: string;
  hold_ms: number;
  action_kind: string;
  action_value: string;
  enabled: boolean;
  updated_at: string;
}

export interface KeyMappingConflict {
  mapping_a_id: string;
  mapping_b_id: string;
  reason: string;
}

export interface MicTestResult {
  captured_samples: number;
  sample_rate_hz: number;
  peak_level: number;
  rms_dbfs: number;
  signal_detected: boolean;
  summary: string;
}

export interface SpeakerTestResult {
  played: boolean;
  channel: string;
  summary: string;
}

export interface AudioMixerState {
  sinks: MixerEndpoint[];
  sources: MixerEndpoint[];
  streams: MixerStream[];
}

export interface MixerEndpoint {
  id: number;
  name: string;
  description: string;
  media_class: string;
  volume_pct: number;
  muted: boolean;
  is_default: boolean;
}

export interface MixerStream {
  id: number;
  app_name: string;
  media_name: string;
  direction: string;
  device_id: number;
  volume_pct: number;
  muted: boolean;
}

export interface PrivacyScreenStatus {
  supported_by_drm: boolean;
  connector_name?: string | null;
  sw_state?: string | null;
  hw_state?: string | null;
  wmi_driver_loaded: boolean;
  explanation: string;
}

export interface KernelRegressionFinding {
  affected_area: string;
  current_kernel: string;
  previous_working_kernel?: string | null;
  evidence: string;
  fix_paths: {
    title: string;
    description: string;
    kind: string;
    requires_explicit_authorization: boolean;
  }[];
}

export interface AutomatedScanReport {
  profile: MachineProfile;
  /** Every real diagnosis from the scan, healthy or not. */
  diagnostics: DiagnosisReport[];
  /** Abnormal/actionable reports only (compatibility field). */
  issues: DiagnosisReport[];
  regressions: KernelRegressionFinding[];
  smart_candidates: SmartRepairCandidate[];
  scanned_at: string;
}

export type Subsystem =
  | "audio"
  | "input"
  | "network"
  | "bluetooth"
  | "display"
  | "biometrics"
  | "camera"
  | "power"
  | "kernel";

export interface SmartRepairCandidate {
  id: string;
  category: HardwareCategory;
  subsystem: Subsystem;
  title: string;
  problem: string;
  likely_cause: string;
  evidence: string[];
  strategy: RepairStrategy;
  rank_basis: string;
  side_effects: string[];
  requires_privilege: boolean;
  requires_restart: boolean;
  may_interrupt_connectivity: boolean;
  verification_note: string;
}

export interface HardwareGapNote {
  category: HardwareCategory;
  explanation: string;
}

export interface MachineSummary {
  model: string;
  distro: string;
  kernel: string;
  desktop: string;
}

export interface SmartRepairPlan {
  candidates: SmartRepairCandidate[];
  healthy_categories: string[];
  hardware_gaps: HardwareGapNote[];
  machine: MachineSummary;
}

/** Emitted while the 13 subsystems are inspected, one event per category. */
export interface SmartPlanProgress {
  step_index: number;
  total_steps: number;
  category: string;
  message: string;
}

/** Emitted before and after each selected repair in a batch. */
export interface SmartBatchProgress {
  step_index: number;
  total_steps: number;
  title: string;
  subsystem: string;
  message: string;
}

export interface SmartRepairItemResult {
  candidate_id: string;
  subsystem: string;
  strategy_id: string;
  title: string;
  applied: boolean;
  verified: boolean;
  rolled_back: boolean;
  requires_reboot: boolean;
  message: string;
  transaction_id: string | null;
  skipped_lock_conflict: boolean;
}

export interface SmartRepairBatchResult {
  results: SmartRepairItemResult[];
  applied_count: number;
  verified_count: number;
  failed_count: number;
  skipped_count: number;
}

export interface RepairTransactionRecord {
  id: string;
  timestamp: string;
  category: string;
  strategy_id: string;
  strategy_title: string;
  status: string;
  operations_json: string;
  backup_dir: string;
  verification_json?: string | null;
}

export interface WifiPingSummary {
  transmitted: number;
  received: number;
  loss_pct: number;
  avg_ms: number | null;
  min_ms: number | null;
  max_ms: number | null;
}

export interface WifiInterfaceSummary {
  name: string;
  driver: string;
  connected: boolean;
  signal_dbm: number | null;
  band: string | null;
}

export interface WifiLinkDetails {
  interface: string;
  driver: string;
  firmware_version: string | null;
  ssid: string | null;
  signal_dbm: number | null;
  signal_avg_dbm: number | null;
  connected_seconds: number | null;
  gateway: string | null;
  ping: WifiPingSummary | null;
  error_signatures: string[];
  kernel_log_available: boolean;
  candidates: WifiInterfaceSummary[];
}

export interface WifiHealthSnapshot {
  id: string;
  timestamp: string;
  kernel_release: string;
  interface: string;
  driver: string;
  firmware_version: string | null;
  connected: boolean;
  band: string | null;
  frequency_mhz: number | null;
  signal_dbm: number | null;
  noise_dbm: number | null;
  link_quality_pct: number | null;
  tx_bitrate_mbps: number | null;
  rx_bitrate_mbps: number | null;
  expected_throughput_mbps: number | null;
  tx_packets_delta: number | null;
  tx_retries_delta: number | null;
  tx_failed_delta: number | null;
  beacon_loss_delta: number | null;
  retry_ratio_pct: number | null;
  ping_avg_ms: number | null;
  ping_loss_pct: number | null;
  probe_seconds: number;
  driver_error_count: number;
  error_signatures_json: string;
  health_score: number;
  verdict: string;
  summary: string;
}

export interface WifiHealthComparison {
  has_baseline: boolean;
  verdict: string;
  current_kernel: string;
  current_timestamp: string | null;
  baseline_kernel: string | null;
  baseline_timestamp: string | null;
  baseline_driver: string | null;
  current_driver: string;
  signal_delta_db: number | null;
  retry_ratio_delta_pct: number | null;
  ping_avg_delta_ms: number | null;
  ping_loss_delta_pct: number | null;
  beacon_loss_rate_delta_per_min: number | null;
  driver_error_delta: number | null;
  summary: string;
}

export interface WifiProbeReport {
  snapshot: WifiHealthSnapshot;
  comparison: WifiHealthComparison;
  details: WifiLinkDetails;
}

export interface RepairProgressEvent {
  stage: string;
  message: string;
  step_index: number;
  total_steps: number;
}
