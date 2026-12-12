pub mod db;
pub mod regression;
pub mod repair;
pub mod system;

pub use db::{KeyMappingRecord, KeyProfileRecord, KernelSnapshot, KnowledgeStore, RepairTransactionRecord};
pub use regression::{detect_kernel_regressions, InstalledKernel, KernelRegressionFinding, RegressionFixPath};
pub use repair::{
    DiagnosisReport, DiagnosticStep, HardwareCategory, PrivilegedCommand, PrivilegedResponse,
    RepairOperation, RepairProgressEvent, RepairRiskLevel, RepairStrategy, RepairTransactionResult,
    VerificationOutcome, run_privileged_command,
};
pub use system::{
    DesktopEnvironment, DisplayServer, MachineProfile, PackageManager, detect_machine_profile,
    map_package_name, read_sysfs_trimmed, run_cmd_capture,
};
