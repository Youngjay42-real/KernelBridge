pub mod desktop_bindings;
pub mod diagnosis;
pub mod discovery;
pub mod remapper;
pub mod sysfs_input;

pub use desktop_bindings::{apply_desktop_shortcut, inspect_desktop_bindings, DesktopBindingStatus};
pub use diagnosis::{diagnose_special_keys, verify_special_keys, SpecialKeyFamily, SpecialKeyInventory};
pub use discovery::{discover_button_press, DiscoveredButtonEvent, DiscoveryOutcome};
pub use remapper::{
    detect_mapping_conflicts, export_remap_rules_and_service, KeyMappingConflict,
    RemapConfigBundle, RemapDaemonRunner, TriggerMode,
};
pub use sysfs_input::{enumerate_input_devices, inspect_input_drivers, InputDeviceInfo, InputDriverState};
