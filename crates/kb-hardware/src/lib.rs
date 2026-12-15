pub mod biometrics;
pub mod extended;
pub mod gpu;
pub mod privacy_screen;
pub mod wifi_health;

pub use biometrics::{
    diagnose_facial_recognition, diagnose_fingerprint, run_fprintd_enroll_step,
    run_fprintd_verify, BiometricDeviceDetail,
};
pub use extended::{diagnose_extended_category, list_kbd_backlight_leds, set_kbd_backlight_brightness};
pub use gpu::{assess_gpu, diagnose_gpu, inspect_gpus, verify_gpu_repair, GpuDevice, GpuFacts, GpuVendor};
pub use privacy_screen::{diagnose_privacy_screen, get_privacy_screen_state, set_privacy_screen_state, PrivacyScreenStatus};
pub use wifi_health::{
    collect_wifi_link, probe_wifi_health, PingSummary, WifiInterfaceSummary, WifiLinkDetails,
    WifiLinkSample, WifiProbeReport,
};
