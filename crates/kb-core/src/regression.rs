use crate::db::{KernelSnapshot, KnowledgeStore};
use crate::system::{read_sysfs_trimmed, MachineProfile};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledKernel {
    pub release: String,
    pub is_current: bool,
    pub has_vmlinuz: bool,
    pub has_modules_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegressionFixPath {
    pub title: String,
    pub description: String,
    pub kind: String, // "modprobe_workaround" | "distro_kernel_update" | "boot_previous_kernel"
    pub requires_explicit_authorization: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelRegressionFinding {
    pub affected_area: String,
    pub current_kernel: String,
    pub previous_working_kernel: Option<String>,
    pub evidence: String,
    pub fix_paths: Vec<RegressionFixPath>,
}

pub fn list_installed_kernels(current: &str) -> Vec<InstalledKernel> {
    let mut releases = BTreeSet::new();
    if let Ok(entries) = fs::read_dir("/lib/modules") {
        for e in entries.flatten() {
            if e.path().is_dir() {
                releases.insert(e.file_name().to_string_lossy().to_string());
            }
        }
    }
    if let Ok(entries) = fs::read_dir("/boot") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(rel) = name.strip_prefix("vmlinuz-") {
                releases.insert(rel.to_string());
            }
        }
    }
    releases
        .into_iter()
        .map(|rel| InstalledKernel {
            is_current: rel == current,
            has_vmlinuz: std::path::Path::new(&format!("/boot/vmlinuz-{rel}")).exists(),
            has_modules_dir: std::path::Path::new(&format!("/lib/modules/{rel}")).exists(),
            release: rel,
        })
        .collect()
}

pub fn capture_current_snapshot(
    store: &KnowledgeStore,
    profile: &MachineProfile,
    working_categories: Vec<String>,
) -> anyhow::Result<KernelSnapshot> {
    let loaded_modules = read_loaded_relevant_modules();
    let input_names = read_input_device_names();
    let snap = KernelSnapshot {
        id: Uuid::new_v4().to_string(),
        kernel_release: profile.kernel_release.clone(),
        timestamp: Utc::now().to_rfc3339(),
        modules_json: serde_json::to_string(&loaded_modules)?,
        audio_codecs_json: serde_json::to_string(&profile.detected_capabilities.audio_codecs)?,
        input_devices_json: serde_json::to_string(&input_names)?,
        working_categories_json: serde_json::to_string(&working_categories)?,
    };
    store.save_kernel_snapshot(&snap)?;
    Ok(snap)
}

pub fn detect_kernel_regressions(
    store: &KnowledgeStore,
    profile: &MachineProfile,
) -> Vec<KernelRegressionFinding> {
    let mut findings = Vec::new();
    let installed = list_installed_kernels(&profile.kernel_release);
    let older_kernels: Vec<_> = installed.iter().filter(|k| !k.is_current && k.has_vmlinuz).collect();

    let snapshots = store.list_kernel_snapshots().unwrap_or_default();
    let current_modules = read_loaded_relevant_modules();
    let current_inputs = read_input_device_names();

    // Check against earlier kernel snapshots recorded by KernelBridge
    if let Some(prev) = snapshots
        .iter()
        .find(|s| s.kernel_release != profile.kernel_release)
    {
        let prev_inputs: Vec<String> =
            serde_json::from_str(&prev.input_devices_json).unwrap_or_default();
        let missing_inputs: Vec<String> = prev_inputs
            .into_iter()
            .filter(|name| !current_inputs.contains(name))
            .collect();
        if !missing_inputs.is_empty() {
            findings.push(KernelRegressionFinding {
                affected_area: "Input / Hotkey Devices".to_string(),
                current_kernel: profile.kernel_release.clone(),
                previous_working_kernel: Some(prev.kernel_release.clone()),
                evidence: format!(
                    "Input device(s) present under kernel {} are absent on {}: {}",
                    prev.kernel_release,
                    profile.kernel_release,
                    missing_inputs.join(", ")
                ),
                fix_paths: vec![
                    RegressionFixPath {
                        title: "Apply verified platform module parameters".to_string(),
                        description: "Check intel_hid / intel_vbtn / hp_wmi probe parameters and reload driver.".to_string(),
                        kind: "modprobe_workaround".to_string(),
                        requires_explicit_authorization: false,
                    },
                    RegressionFixPath {
                        title: format!("Boot previously installed kernel {} for verification", prev.kernel_release),
                        description: "Kernel and bootloader changes are never applied automatically; choose from GRUB/systemd-boot at reboot if workarounds fail.".to_string(),
                        kind: "boot_previous_kernel".to_string(),
                        requires_explicit_authorization: true,
                    },
                ],
            });
        }
    }

    // Real-time module parameter regression checks (e.g. intel_hid enable_5_button_array on 2-in-1s on newer kernels)
    if profile.is_convertible
        && current_modules.iter().any(|m| m == "intel_hid")
        && read_sysfs_trimmed("/sys/module/intel_hid/parameters/enable_5_button_array")
            .as_deref()
            == Some("N")
    {
        let prev_k = older_kernels.last().map(|k| k.release.clone());
        findings.push(KernelRegressionFinding {
            affected_area: "Convertible 5-Button Array / Side Volume Buttons".to_string(),
            current_kernel: profile.kernel_release.clone(),
            previous_working_kernel: prev_k,
            evidence: "intel_hid is loaded with enable_5_button_array=N on a convertible chassis, which suppresses ACPI INT33D5 5-button array events on kernels that do not quirk this DMI model.".to_string(),
            fix_paths: vec![
                RegressionFixPath {
                    title: "Enable intel_hid.enable_5_button_array=1".to_string(),
                    description: "Applies a persistent /etc/modprobe.d configuration and reloads intel_hid without changing your kernel.".to_string(),
                    kind: "modprobe_workaround".to_string(),
                    requires_explicit_authorization: false,
                },
            ],
        });
    }

    findings
}

fn read_loaded_relevant_modules() -> Vec<String> {
    let Ok(proc_modules) = fs::read_to_string("/proc/modules") else {
        return Vec::new();
    };
    let interesting = [
        "intel_hid",
        "intel_vbtn",
        "hp_wmi",
        "thinkpad_acpi",
        "asus_wmi",
        "dell_wmi",
        "snd_hda_intel",
        "snd_hda_codec_conexant",
        "snd_sof_pci_intel_skl",
        "uvcvideo",
        "iwlwifi",
        "btusb",
    ];
    proc_modules
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .filter(|m| interesting.contains(m))
        .map(|s| s.to_string())
        .collect()
}

fn read_input_device_names() -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = fs::read_dir("/sys/class/input") {
        for e in entries.flatten() {
            if e.file_name().to_string_lossy().starts_with("event") {
                if let Some(name) = read_sysfs_trimmed(e.path().join("device/name")) {
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
        }
    }
    names
}
