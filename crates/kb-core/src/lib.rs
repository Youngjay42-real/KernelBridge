pub mod db;
pub mod regression;
pub mod repair;
pub mod smart_repair;
pub mod system;
pub mod wifi;

pub use db::{
    KeyMappingRecord, KeyProfileRecord, KernelSnapshot, KnowledgeStore, RepairTransactionRecord,
    WifiHealthSnapshot,
};
pub use regression::{
    detect_kernel_regressions, InstalledKernel, KernelRegressionFinding, RegressionFixPath,
};
pub use repair::{
    run_privileged_command, DiagnosisReport, DiagnosticStep, HardwareCategory, PrivilegedCommand,
    PrivilegedResponse, RepairOperation, RepairProgressEvent, RepairRiskLevel, RepairStrategy,
    RepairTransactionResult, VerificationOutcome,
};
pub use system::{
    detect_machine_profile, map_package_name, read_sysfs_trimmed, run_cmd_capture,
    DesktopEnvironment, DisplayServer, MachineProfile, PackageManager,
};
pub use smart_repair::{build_smart_candidates, subsystem_for_category, SmartRepairCandidate, Subsystem};
pub use wifi::{compare_wifi_health, WifiHealthComparison};
