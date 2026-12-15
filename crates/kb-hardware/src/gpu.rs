//! GPU / graphics diagnosis: enumerates display devices from sysfs, checks
//! which kernel driver owns each one, and verifies the rendering stack
//! functionally instead of trusting that a loaded module means a working GPU.
//!
//! Repairs stay inside the existing typed-operation vocabulary: distro driver
//! or firmware packages (`InstallPackages`), a nouveau blacklist modprobe rule
//! (`WriteModprobeConf`), and restarting `nvidia-persistenced`. Display
//! drivers are never live-reloaded — every driver-changing strategy requires
//! a reboot and says so, because unloading the driver that owns the current
//! session is how users end up with a black screen.

use kb_core::{
    read_sysfs_trimmed, run_cmd_capture, DiagnosisReport, DiagnosticStep, HardwareCategory,
    MachineProfile, PackageManager, RepairOperation, RepairRiskLevel, RepairStrategy,
    VerificationOutcome,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Aspeed,
    Unknown(u32),
}

impl GpuVendor {
    pub fn from_pci_id(id: u32) -> Self {
        match id {
            0x10de => GpuVendor::Nvidia,
            0x1002 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            0x1a03 => GpuVendor::Aspeed,
            other => GpuVendor::Unknown(other),
        }
    }

    pub fn name(&self) -> String {
        match self {
            GpuVendor::Nvidia => "NVIDIA".to_string(),
            GpuVendor::Amd => "AMD".to_string(),
            GpuVendor::Intel => "Intel".to_string(),
            GpuVendor::Aspeed => "ASPEED".to_string(),
            GpuVendor::Unknown(id) => format!("Unknown vendor 0x{:04x}", id),
        }
    }

    /// Kernel drivers that are the correct owner for this vendor's OOP
    /// hardware. Anything else bound to the device is reported, not hidden.
    fn expected_drivers(&self) -> &'static [&'static str] {
        match self {
            GpuVendor::Nvidia => &["nvidia"],
            GpuVendor::Amd => &["amdgpu"],
            GpuVendor::Intel => &["i915", "xe"],
            GpuVendor::Aspeed => &["ast"],
            GpuVendor::Unknown(_) => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuConnector {
    pub name: String,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuDevice {
    pub pci_address: String,
    pub vendor: GpuVendor,
    pub vendor_id: u32,
    pub device_id: u32,
    /// PCI class code, e.g. 0x030000 VGA, 0x030200 3D controller.
    pub class_code: u32,
    pub driver: Option<String>,
    pub drm_card: Option<String>,
    pub connectors: Vec<GpuConnector>,
}

impl GpuDevice {
    pub fn label(&self) -> String {
        format!(
            "{} {:04x}:{:04x} ({})",
            self.vendor.name(),
            self.vendor_id,
            self.device_id,
            self.pci_address
        )
    }
}

fn parse_hex_file(path: &Path) -> Option<u32> {
    let raw = read_sysfs_trimmed(path)?;
    u32::from_str_radix(raw.trim_start_matches("0x"), 16).ok()
}

/// Enumerate display devices under the given sysfs roots. Production passes
/// `/sys/bus/pci/devices` and `/sys/class/drm`; tests pass fixtures.
pub fn inspect_gpus_at(pci_devices: &Path, drm_class: &Path) -> Vec<GpuDevice> {
    let mut devices = Vec::new();
    let Ok(entries) = fs::read_dir(pci_devices) else {
        return devices;
    };

    // Map each DRM card to the PCI address its `device` symlink points at.
    let mut card_owner: Vec<(String, String)> = Vec::new();
    if let Ok(drm_entries) = fs::read_dir(drm_class) {
        for entry in drm_entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let is_card = name.starts_with("card")
                && name.len() > 4
                && name[4..].chars().all(|c| c.is_ascii_digit());
            if !is_card {
                continue;
            }
            if let Ok(target) = fs::read_link(entry.path().join("device")) {
                card_owner.push((name, target.to_string_lossy().to_string()));
            }
        }
    }

    for entry in entries.flatten() {
        let dir = entry.path();
        let Some(class_code) = parse_hex_file(&dir.join("class")) else {
            continue;
        };
        // Class 0x03xxxx is display territory; audio functions (0x0403)
        // on the same card must not be mistaken for GPUs.
        if class_code >> 16 != 0x03 {
            continue;
        }
        let vendor_id = parse_hex_file(&dir.join("vendor")).unwrap_or(0);
        let device_id = parse_hex_file(&dir.join("device")).unwrap_or(0);
        let pci_address = entry.file_name().to_string_lossy().to_string();
        let driver = fs::read_link(dir.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()));

        let drm_card = card_owner
            .iter()
            .find(|(_, target)| target.contains(&pci_address))
            .map(|(card, _)| card.clone());

        let mut connectors = Vec::new();
        if let Some(card) = &drm_card {
            let prefix = format!("{card}-");
            if let Ok(drm_entries) = fs::read_dir(drm_class) {
                for conn in drm_entries.flatten() {
                    let name = conn.file_name().to_string_lossy().to_string();
                    if let Some(short) = name.strip_prefix(&prefix) {
                        let connected = read_sysfs_trimmed(conn.path().join("status"))
                            .map(|s| s == "connected")
                            .unwrap_or(false);
                        connectors.push(GpuConnector {
                            name: short.to_string(),
                            connected,
                        });
                    }
                }
            }
            connectors.sort_by(|a, b| a.name.cmp(&b.name));
        }

        devices.push(GpuDevice {
            pci_address,
            vendor: GpuVendor::from_pci_id(vendor_id),
            vendor_id,
            device_id,
            class_code,
            driver,
            drm_card,
            connectors,
        });
    }

    devices.sort_by(|a, b| a.pci_address.cmp(&b.pci_address));
    devices
}

pub fn inspect_gpus() -> Vec<GpuDevice> {
    inspect_gpus_at(Path::new("/sys/bus/pci/devices"), Path::new("/sys/class/drm"))
}

/// Evidence gathered from fixed-argument commands and well-known paths.
/// Split from the assessment so the decision logic is unit-testable with
/// fabricated facts.
#[derive(Debug, Default, Clone)]
pub struct GpuFacts {
    pub secure_boot: Option<bool>,
    /// Concrete package `ubuntu-drivers` recommends, e.g. `nvidia-driver-580`.
    pub ubuntu_recommended_nvidia: Option<String>,
    /// Trimmed successful `nvidia-smi --query-gpu=name,driver_version` output.
    pub nvidia_smi: Option<String>,
    pub glx_renderer: Option<String>,
    pub glx_direct_rendering: Option<bool>,
    /// Recent kernel-log lines matching GPU error signatures (6h window).
    pub journal_gpu_errors: Vec<String>,
    /// `nvidia-persistenced.service` is enabled but not active.
    pub nvidia_persistenced_inactive: bool,
    /// The proprietary NVIDIA module is present on disk/in sysfs even though
    /// it does not currently own the device.
    pub nvidia_module_present: bool,
    pub rpmfusion_present: bool,
}

fn gather_facts(devices: &[GpuDevice]) -> GpuFacts {
    let secure_boot = read_sysfs_trimmed("/sys/kernel/security/secureboot")
        .map(|s| s == "1");

    let ubuntu_recommended_nvidia = run_cmd_capture("ubuntu-drivers", &["devices"])
        .and_then(|out| parse_recommended_nvidia_package(&out));

    let nvidia_bound = devices
        .iter()
        .any(|d| d.vendor == GpuVendor::Nvidia && d.driver.as_deref() == Some("nvidia"));
    let nvidia_smi = if nvidia_bound {
        run_cmd_capture(
            "nvidia-smi",
            &["--query-gpu=name,driver_version", "--format=csv,noheader"],
        )
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    } else {
        None
    };

    let (glx_renderer, glx_direct_rendering) = match run_cmd_capture("glxinfo", &["-B"]) {
        Some(out) => {
            let renderer = out.lines().find_map(|l| {
                l.trim()
                    .strip_prefix("OpenGL renderer string:")
                    .map(|s| s.trim().to_string())
            });
            let direct = out
                .lines()
                .find_map(|l| l.trim().strip_prefix("direct rendering:"))
                .map(|s| s.trim().eq_ignore_ascii_case("yes"));
            (renderer, direct)
        }
        None => (None, None),
    };

    let journal_gpu_errors = run_cmd_capture(
        "journalctl",
        &["-k", "--since", "6 hours ago", "--no-pager", "-n", "800"],
    )
    .map(|out| gpu_error_lines(&out))
    .unwrap_or_default();

    let service_state = |arg: &str| {
        Command::new("systemctl")
            .args([arg, "--quiet", "nvidia-persistenced.service"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    let nvidia_persistenced_inactive =
        nvidia_bound && service_state("is-enabled") && !service_state("is-active");

    let nvidia_module_present = Path::new("/sys/module/nvidia").exists();

    let rpmfusion_present = fs::read_dir("/etc/yum.repos.d")
        .map(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains("rpmfusion")
            })
        })
        .unwrap_or(false);

    GpuFacts {
        secure_boot,
        ubuntu_recommended_nvidia,
        nvidia_smi,
        glx_renderer,
        glx_direct_rendering,
        journal_gpu_errors,
        nvidia_persistenced_inactive,
        nvidia_module_present,
        rpmfusion_present,
    }
}

/// Extract the recommended proprietary driver package from
/// `ubuntu-drivers devices` output, preferring the line that says so.
fn parse_recommended_nvidia_package(output: &str) -> Option<String> {
    let mut fallback = None;
    for line in output.lines() {
        let Some(rest) = line.trim().strip_prefix("driver") else {
            continue;
        };
        let Some((_, value)) = rest.split_once(':') else {
            continue;
        };
        let token = value.trim().split_whitespace().next().unwrap_or("");
        let is_nvidia_branch = token
            .strip_prefix("nvidia-driver-")
            .map(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
            .unwrap_or(false);
        if !is_nvidia_branch {
            continue;
        }
        if line.contains("recommended") {
            return Some(token.to_string());
        }
        if fallback.is_none() {
            fallback = Some(token.to_string());
        }
    }
    fallback
}

fn gpu_error_lines(journal: &str) -> Vec<String> {
    let needles = ["amdgpu", "nvidia", "nouveau", "i915", "drm"];
    let badness = ["error", "fail", "fault", "timed out", "hung", "failed"];
    journal
        .lines()
        .filter(|line| {
            let lower = line.to_lowercase();
            needles.iter().any(|n| lower.contains(n))
                && badness.iter().any(|b| lower.contains(b))
        })
        .take(3)
        .map(|l| l.chars().take(220).collect())
        .collect()
}

fn has_amdgpu_firmware_errors(facts: &GpuFacts) -> bool {
    facts.journal_gpu_errors.iter().any(|l| {
        let lower = l.to_lowercase();
        lower.contains("amdgpu") && lower.contains("firmware")
    })
}

pub fn diagnose_gpu(profile: &MachineProfile) -> DiagnosisReport {
    let devices = inspect_gpus();
    let facts = gather_facts(&devices);
    assess_gpu(&devices, &facts, &profile.package_manager)
}

fn step(layer: &str, status: &str, summary: String, evidence: String) -> DiagnosticStep {
    DiagnosticStep {
        layer: layer.to_string(),
        status: status.to_string(),
        summary,
        evidence,
    }
}

/// Pure assessment: devices + facts in, diagnosis report out.
pub fn assess_gpu(
    devices: &[GpuDevice],
    facts: &GpuFacts,
    package_manager: &PackageManager,
) -> DiagnosisReport {
    let mut steps: Vec<DiagnosticStep> = Vec::new();
    let mut strategies: Vec<RepairStrategy> = Vec::new();
    let mut gaps: Vec<String> = Vec::new();

    // --- Layer 1: device enumeration -------------------------------------
    if devices.is_empty() {
        steps.push(step(
            "GPU Detection",
            "failed",
            "No PCI display device was enumerated on this machine".to_string(),
            "Scanned /sys/bus/pci/devices for class 0x03xxxx".to_string(),
        ));
        gaps.push(
            "No GPU is visible to the kernel. On a virtual machine without GPU passthrough, or a headless/container environment, there is no display hardware for KernelBridge to repair — this is an environment limitation, not a driver fault it can fix."
                .to_string(),
        );
        return DiagnosisReport {
            category: HardwareCategory::Graphics,
            healthy: false,
            problem_summary: "No display adapter found".to_string(),
            root_cause: "The kernel enumerated no PCI display-class device".to_string(),
            steps,
            strategies,
            hardware_gap_explanation: Some(gaps.join(" ")),
        };
    }

    let enumeration: Vec<String> = devices
        .iter()
        .map(|d| {
            format!(
                "{} class=0x{:06x} driver={}",
                d.label(),
                d.class_code,
                d.driver.as_deref().unwrap_or("none")
            )
        })
        .collect();
    steps.push(step(
        "GPU Detection",
        "ok",
        format!(
            "{} display device(s): {}",
            devices.len(),
            devices
                .iter()
                .map(|d| d.label())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        enumeration.join("; "),
    ));

    // --- Layer 2: kernel driver binding ----------------------------------
    let mut binding_problems: Vec<String> = Vec::new();
    let mut binding_notes: Vec<String> = Vec::new();
    let mut binding_failed = false;

    for dev in devices {
        let expected = dev.vendor.expected_drivers();
        match dev.driver.as_deref() {
            Some(driver) if expected.contains(&driver) => {
                binding_notes.push(format!("{} → {}", dev.label(), driver));
            }
            Some("nouveau") if dev.vendor == GpuVendor::Nvidia => {
                binding_problems.push(format!(
                    "{} is using the open-source nouveau driver instead of the proprietary NVIDIA driver",
                    dev.label()
                ));
                binding_notes.push(format!("{} → nouveau (open driver)", dev.label()));
            }
            Some("radeon") if dev.vendor == GpuVendor::Amd => {
                binding_problems.push(format!(
                    "{} is bound to the legacy radeon driver instead of amdgpu",
                    dev.label()
                ));
                binding_notes.push(format!("{} → radeon (legacy)", dev.label()));
                gaps.push(
                    "radeon vs amdgpu depends on the GPU generation: Southern Islands/Sea Islands cards need explicit kernel parameters (amdgpu.si_support / ci_support) to use amdgpu, and older cards only support radeon. KernelBridge will not guess the generation — if the display works on radeon, leave it; if it does not, consult your distribution's amdgpu documentation for your exact model."
                        .to_string(),
                );
            }
            Some(driver) => {
                binding_failed = true;
                binding_problems.push(format!(
                    "{} is bound to unexpected driver `{}`",
                    dev.label(),
                    driver
                ));
                binding_notes.push(format!("{} → {}", dev.label(), driver));
            }
            None => {
                binding_failed = true;
                binding_problems.push(format!(
                    "{} has no kernel driver bound — the display stack cannot drive it",
                    dev.label()
                ));
                binding_notes.push(format!("{} → no driver", dev.label()));
            }
        }
    }

    let binding_status = if binding_failed {
        "failed"
    } else if binding_problems.is_empty() {
        "ok"
    } else {
        "warning"
    };
    steps.push(step(
        "Kernel Driver Binding",
        binding_status,
        if binding_problems.is_empty() {
            format!(
                "Every GPU is owned by its expected kernel driver: {}",
                binding_notes.join("; ")
            )
        } else {
            binding_problems.join("; ")
        },
        binding_notes.join("; "),
    ));

    // --- Layer 3: display outputs ----------------------------------------
    let mut connected_total = 0usize;
    let mut outputs_summary: Vec<String> = Vec::new();
    let mut any_drm_card = false;
    for dev in devices {
        if let Some(card) = &dev.drm_card {
            any_drm_card = true;
            let connected: Vec<&str> = dev
                .connectors
                .iter()
                .filter(|c| c.connected)
                .map(|c| c.name.as_str())
                .collect();
            connected_total += connected.len();
            outputs_summary.push(format!(
                "{} ({}): {}",
                card,
                dev.vendor.name(),
                if connected.is_empty() {
                    "no connected outputs".to_string()
                } else {
                    format!("connected: {}", connected.join(", "))
                }
            ));
        }
    }
    if any_drm_card {
        steps.push(step(
            "Display Outputs",
            if connected_total > 0 { "ok" } else { "warning" },
            if connected_total > 0 {
                format!(
                    "{} connected display output(s) reported by DRM",
                    connected_total
                )
            } else {
                "DRM cards exist but no connected display output is reported"
                    .to_string()
            },
            outputs_summary.join("; "),
        ));
    } else {
        steps.push(step(
            "Display Outputs",
            "unsupported",
            "No DRM card is enumerated for any GPU, so no display output can be driven yet"
                .to_string(),
            outputs_summary.join("; "),
        ));
    }

    // Hybrid systems: an iGPU driving the panel plus a discrete GPU for
    // render offload is normal and must not be reported as a missing display.
    if devices.len() > 1 {
        steps.push(step(
            "Hybrid Graphics",
            "ok",
            format!(
                "Multiple GPUs detected ({}). A discrete GPU without attached displays is normal on hybrid laptops — the integrated GPU drives the panel and the discrete GPU renders on demand (PRIME offload).",
                devices
                    .iter()
                    .map(|d| format!("{} ({})", d.vendor.name(), d.driver.as_deref().unwrap_or("no driver")))
                    .collect::<Vec<_>>()
                    .join(" + ")
            ),
            enumeration.join("; "),
        ));
    }

    // --- Layer 4: functional rendering (glxinfo) -------------------------
    let mut glx_failed = false;
    if let Some(direct) = facts.glx_direct_rendering {
        if direct {
            steps.push(step(
                "OpenGL Functional Check",
                "ok",
                format!(
                    "Direct rendering is working{}",
                    facts
                        .glx_renderer
                        .as_ref()
                        .map(|r| format!(" via {}", r))
                        .unwrap_or_default()
                ),
                format!("glxinfo -B: renderer={:?}", facts.glx_renderer),
            ));
        } else {
            glx_failed = true;
            steps.push(step(
                "OpenGL Functional Check",
                "failed",
                "glxinfo reports direct rendering is DISABLED — the GL stack is falling back to software rendering"
                    .to_string(),
                format!("glxinfo -B: renderer={:?}", facts.glx_renderer),
            ));
        }
    }

    // --- Layer 5: NVIDIA functional check --------------------------------
    let nvidia_devices: Vec<&GpuDevice> = devices
        .iter()
        .filter(|d| d.vendor == GpuVendor::Nvidia)
        .collect();
    let nvidia_proprietary_bound = nvidia_devices
        .iter()
        .any(|d| d.driver.as_deref() == Some("nvidia"));
    if nvidia_proprietary_bound {
        match &facts.nvidia_smi {
            Some(output) => steps.push(step(
                "NVIDIA Driver Check",
                "ok",
                format!("nvidia-smi reports: {}", output.replace('\n', "; ")),
                "nvidia-smi --query-gpu=name,driver_version".to_string(),
            )),
            None => steps.push(step(
                "NVIDIA Driver Check",
                "warning",
                "The nvidia module owns the device but nvidia-smi could not query it (tool missing or driver communication failed)"
                    .to_string(),
                "nvidia-smi --query-gpu=name,driver_version".to_string(),
            )),
        }
    }

    // --- Layer 6: recent kernel GPU errors --------------------------------
    if !facts.journal_gpu_errors.is_empty() {
        steps.push(step(
            "Kernel GPU Errors (6h)",
            "warning",
            format!(
                "{} GPU error signature(s) in the kernel log",
                facts.journal_gpu_errors.len()
            ),
            facts.journal_gpu_errors.join(" | "),
        ));
    }

    // --- Strategies --------------------------------------------------------
    let secure_boot_note = if facts.secure_boot == Some(true) {
        " Secure Boot is enabled on this machine: the distribution-signed driver package should load, but unsigned kernel modules would be refused by the kernel."
    } else {
        ""
    };

    let nvidia_needs_proprietary = nvidia_devices
        .iter()
        .any(|d| d.driver.as_deref() != Some("nvidia"));
    if nvidia_needs_proprietary {
        let logical_package: Option<String> = match package_manager {
            PackageManager::Apt => Some(
                facts
                    .ubuntu_recommended_nvidia
                    .clone()
                    .unwrap_or_else(|| "nvidia-driver".to_string()),
            ),
            PackageManager::Dnf if facts.rpmfusion_present => {
                Some("nvidia-driver".to_string())
            }
            _ => None,
        };

        match &logical_package {
            Some(logical) => {
                strategies.push(RepairStrategy {
                    id: "install_nvidia_driver".to_string(),
                    title: "Install the proprietary NVIDIA driver".to_string(),
                    explanation: format!(
                        "Installs the distribution's NVIDIA kernel driver package (`{}`).{} The open nouveau driver only provides basic display output for NVIDIA hardware — no CUDA/compute, weaker power management, and no G-SYNC. A reboot is required before the new driver can bind.",
                        logical, secure_boot_note
                    ),
                    risk: RepairRiskLevel::Medium,
                    requires_privilege: true,
                    requires_reboot_for_full_effect: true,
                    source: "built_in".to_string(),
                    operations: vec![RepairOperation::InstallPackages {
                        logical_package: logical.clone(),
                    }],
                    verification_hint:
                        "After reboot, the NVIDIA device should be bound to the `nvidia` driver and `nvidia-smi` should report the GPU."
                            .to_string(),
                });

                if nvidia_devices
                    .iter()
                    .any(|d| d.driver.as_deref() == Some("nouveau"))
                    || facts.nvidia_module_present
                {
                    strategies.push(RepairStrategy {
                        id: "blacklist_nouveau_for_nvidia".to_string(),
                        title: "Blacklist nouveau so the NVIDIA driver can bind".to_string(),
                        explanation: format!(
                            "Writes /etc/modprobe.d/90-kernelbridge-nvidia.conf blacklisting nouveau. nouveau currently owns the NVIDIA device, so the proprietary driver cannot bind until it is excluded at boot.{} If the driver still does not bind after reboot, regenerate the initramfs (`sudo update-initramfs -u` on Debian/Ubuntu) so the blacklist is included in early boot.",
                            secure_boot_note
                        ),
                        risk: RepairRiskLevel::SensitiveAuthOrKernel,
                        requires_privilege: true,
                        requires_reboot_for_full_effect: true,
                        source: "built_in".to_string(),
                        operations: vec![RepairOperation::WriteModprobeConf {
                            filename: "90-kernelbridge-nvidia.conf".to_string(),
                            content: "# KernelBridge: prefer the proprietary NVIDIA driver over nouveau.\nblacklist nouveau\noptions nouveau modeset=0\n".to_string(),
                            reload_module: None,
                        }],
                        verification_hint:
                            "After reboot, /sys/bus/pci/devices/*/driver for the NVIDIA device should read `nvidia`, not `nouveau`."
                                .to_string(),
                    });
                }
            }
            None => {
                gaps.push(
                    "The proprietary NVIDIA driver is not installed, and this distribution's driver source needs a manual step KernelBridge will not guess: Ubuntu/Debian use `ubuntu-drivers` or the `nvidia-driver-*` package, Fedora needs RPM Fusion's akmod-nvidia, Arch needs nvidia-open-dkms/nvidia-dkms, and openSUSE needs the NVIDIA repository driver. Install the driver for your distribution, reboot, and KernelBridge will then verify the binding."
                        .to_string(),
                );
            }
        }
    }

    let amd_needs_firmware = devices.iter().any(|d| {
        d.vendor == GpuVendor::Amd
            && (d.driver.is_none() || has_amdgpu_firmware_errors(facts))
    });
    if amd_needs_firmware {
        strategies.push(RepairStrategy {
            id: "install_amd_gpu_firmware".to_string(),
            title: "Install AMD GPU firmware (linux-firmware)".to_string(),
            explanation:
                "The AMD GPU has no amdgpu driver bound, or the kernel log shows amdgpu firmware loading failures. Installing the distribution firmware package provides the signed GPU microcode/firmware blobs amdgpu needs; a reboot is required before the driver can bind."
                    .to_string(),
            risk: RepairRiskLevel::Medium,
            requires_privilege: true,
            requires_reboot_for_full_effect: true,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::InstallPackages {
                logical_package: "linux-firmware".to_string(),
            }],
            verification_hint:
                "After reboot, the AMD device should be bound to `amdgpu` and no amdgpu firmware errors should appear in the kernel log."
                    .to_string(),
        });
    }

    if nvidia_proprietary_bound && facts.nvidia_persistenced_inactive {
        strategies.push(RepairStrategy {
            id: "restart_nvidia_persistenced".to_string(),
            title: "Restart the NVIDIA persistence daemon".to_string(),
            explanation:
                "nvidia-persistenced.service is enabled but not active. The daemon keeps the NVIDIA driver loaded between GPU applications, avoiding slow/failing first launches of CUDA and graphics apps."
                    .to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::RestartSystemService {
                unit: "nvidia-persistenced.service".to_string(),
            }],
            verification_hint:
                "systemctl is-active nvidia-persistenced.service should report active.".to_string(),
        });
    }

    for dev in devices {
        if dev.vendor == GpuVendor::Intel && dev.driver.is_none() {
            gaps.push(
                "An Intel GPU without the i915/xe driver bound usually indicates a BIOS/firmware or very new hardware support issue: Intel display drivers ship in the kernel itself, so there is no package to install. A kernel update is the usual remedy."
                    .to_string(),
            );
        }
    }

    let healthy = strategies.is_empty()
        && !binding_failed
        && binding_problems.is_empty()
        && !glx_failed
        && facts.journal_gpu_errors.is_empty();

    let (problem_summary, root_cause) = if healthy {
        (
            "Graphics devices are bound to their kernel drivers and rendering checks pass"
                .to_string(),
            "No fault found in the graphics stack".to_string(),
        )
    } else if let Some(first) = binding_problems.first() {
        let cause = if nvidia_devices
            .iter()
            .any(|d| d.driver.as_deref() == Some("nouveau"))
        {
            "nouveau owns the NVIDIA device; the proprietary driver is not installed or not preferred at boot"
        } else if devices.iter().any(|d| d.driver.is_none()) {
            "no kernel driver is bound to the device"
        } else if devices
            .iter()
            .any(|d| d.vendor == GpuVendor::Amd && d.driver.as_deref() == Some("radeon"))
        {
            "the legacy radeon driver owns a GPU generation that may need amdgpu"
        } else {
            "driver binding does not match the hardware"
        };
        (first.clone(), cause.to_string())
    } else if glx_failed {
        (
            "OpenGL direct rendering is disabled (software fallback)".to_string(),
            "The userspace GL stack cannot hand work to the GPU".to_string(),
        )
    } else if !facts.journal_gpu_errors.is_empty() {
        (
            "Recent kernel GPU error signatures found".to_string(),
            facts.journal_gpu_errors[0].clone(),
        )
    } else {
        (
            "A graphics repair is available".to_string(),
            "See the diagnostic layers for the failing check".to_string(),
        )
    };

    DiagnosisReport {
        category: HardwareCategory::Graphics,
        healthy,
        problem_summary,
        root_cause,
        steps,
        strategies,
        hardware_gap_explanation: if gaps.is_empty() {
            None
        } else {
            Some(gaps.join(" "))
        },
    }
}

/// Post-repair verification for graphics strategies. Reboot-gated strategies
/// are handled by the orchestrator's persistent-config path; this covers the
/// live service restart.
pub fn verify_gpu_repair(strategy: &RepairStrategy) -> VerificationOutcome {
    match strategy.id.as_str() {
        "restart_nvidia_persistenced" => {
            let active = Command::new("systemctl")
                .args(["is-active", "--quiet", "nvidia-persistenced.service"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            VerificationOutcome {
                passed: active,
                summary: if active {
                    "nvidia-persistenced.service is active after the restart.".to_string()
                } else {
                    "nvidia-persistenced.service did not become active.".to_string()
                },
                details: "systemctl is-active --quiet nvidia-persistenced.service".to_string(),
            }
        }
        _ => VerificationOutcome {
            passed: false,
            summary:
                "No live graphics assertion is implemented for this strategy; the change is recorded as applied, not verified."
                    .to_string(),
            details: strategy.verification_hint.clone(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(vendor: GpuVendor, driver: Option<&str>) -> GpuDevice {
        let (vendor_id, device_id) = match &vendor {
            GpuVendor::Nvidia => (0x10de, 0x1f15),
            GpuVendor::Amd => (0x1002, 0x73ff),
            GpuVendor::Intel => (0x8086, 0x5917),
            _ => (0, 0),
        };
        GpuDevice {
            pci_address: "0000:00:02.0".to_string(),
            vendor,
            vendor_id,
            device_id,
            class_code: 0x030000,
            driver: driver.map(|s| s.to_string()),
            drm_card: Some("card0".to_string()),
            connectors: vec![GpuConnector {
                name: "eDP-1".to_string(),
                connected: true,
            }],
        }
    }

    fn facts() -> GpuFacts {
        GpuFacts {
            glx_direct_rendering: Some(true),
            glx_renderer: Some("Mesa Intel UHD".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn intel_only_healthy_machine_has_no_strategies() {
        let report = assess_gpu(
            &[device(GpuVendor::Intel, Some("i915"))],
            &facts(),
            &PackageManager::Apt,
        );
        assert!(report.healthy, "summary: {}", report.problem_summary);
        assert!(report.strategies.is_empty());
        assert!(report
            .steps
            .iter()
            .any(|s| s.layer == "OpenGL Functional Check" && s.status == "ok"));
    }

    #[test]
    fn nvidia_on_nouveau_offers_install_and_blacklist() {
        let mut f = facts();
        f.ubuntu_recommended_nvidia = Some("nvidia-driver-580".to_string());
        let mut intel = device(GpuVendor::Intel, Some("i915"));
        intel.pci_address = "0000:00:02.0".to_string();
        let mut dgpu = device(GpuVendor::Nvidia, Some("nouveau"));
        dgpu.pci_address = "0000:01:00.0".to_string();
        dgpu.drm_card = Some("card1".to_string());
        let report = assess_gpu(&[intel, dgpu], &f, &PackageManager::Apt);
        assert!(!report.healthy);
        let ids: Vec<&str> = report.strategies.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["install_nvidia_driver", "blacklist_nouveau_for_nvidia"]);
        match &report.strategies[0].operations[0] {
            RepairOperation::InstallPackages { logical_package } => {
                assert_eq!(logical_package, "nvidia-driver-580");
            }
            other => panic!("unexpected op {:?}", other),
        }
        assert!(report.strategies.iter().all(|s| s.requires_reboot_for_full_effect));
    }

    #[test]
    fn nvidia_without_driver_on_unoffered_distro_gets_honest_gap() {
        let report = assess_gpu(
            &[device(GpuVendor::Nvidia, None)],
            &facts(),
            &PackageManager::Pacman,
        );
        assert!(!report.healthy);
        assert!(report.strategies.is_empty());
        let gap = report.hardware_gap_explanation.expect("gap recorded");
        assert!(gap.contains("manual step"), "gap: {gap}");
    }

    #[test]
    fn amd_without_driver_offers_firmware_install() {
        let mut f = facts();
        let _ = &mut f;
        let report = assess_gpu(
            &[device(GpuVendor::Amd, None)],
            &f,
            &PackageManager::Apt,
        );
        assert_eq!(report.strategies.len(), 1);
        assert_eq!(report.strategies[0].id, "install_amd_gpu_firmware");
        assert!(report.strategies[0].requires_reboot_for_full_effect);
    }

    #[test]
    fn amd_on_radeon_is_reported_not_auto_repaired() {
        let report = assess_gpu(
            &[device(GpuVendor::Amd, Some("radeon"))],
            &facts(),
            &PackageManager::Apt,
        );
        assert!(!report.healthy);
        assert!(report.strategies.is_empty());
        assert!(report
            .hardware_gap_explanation
            .unwrap_or_default()
            .contains("radeon vs amdgpu"));
    }

    #[test]
    fn no_devices_is_an_environment_gap_not_a_repair() {
        let report = assess_gpu(&[], &facts(), &PackageManager::Apt);
        assert!(!report.healthy);
        assert!(report.strategies.is_empty());
        assert!(report.hardware_gap_explanation.is_some());
    }

    #[test]
    fn persistenced_restart_offered_only_when_inactive() {
        let mut f = facts();
        f.nvidia_persistenced_inactive = true;
        f.nvidia_smi = Some("NVIDIA GeForce, 580.65".to_string());
        let report = assess_gpu(
            &[device(GpuVendor::Nvidia, Some("nvidia"))],
            &f,
            &PackageManager::Apt,
        );
        // Bound correctly + smi ok: the only issue is the inactive daemon,
        // a live (non-reboot) repair verified by is-active read-back.
        assert_eq!(report.strategies.len(), 1);
        assert_eq!(report.strategies[0].id, "restart_nvidia_persistenced");
        assert!(!report.strategies[0].requires_reboot_for_full_effect);
    }

    fn fixture_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kb-gpu-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn inspect_gpus_at_reads_sysfs_fixture_and_skips_audio_functions() {
        let root = fixture_dir("inspect");
        let pci = root.join("bus-pci");
        let drm = root.join("drm");
        // Intel iGPU at 00:02.0 with i915 + card0 + connected eDP.
        let gpu = pci.join("0000:00:02.0");
        write(&gpu.join("class"), "0x030000\n");
        write(&gpu.join("vendor"), "0x8086\n");
        write(&gpu.join("device"), "0x5917\n");
        std::os::unix::fs::symlink("../../../bus/pci/drivers/i915", gpu.join("driver")).unwrap();
        // Its HDMI audio function must be ignored (class 0x040300).
        let audio = pci.join("0000:00:02.1");
        write(&audio.join("class"), "0x040300\n");
        write(&audio.join("vendor"), "0x8086\n");
        write(&audio.join("device"), "0x9d70\n");
        // DRM side.
        let card0 = drm.join("card0");
        fs::create_dir_all(&card0).unwrap();
        std::os::unix::fs::symlink(
            "../../../devices/pci0000:00/0000:00:02.0",
            card0.join("device"),
        )
        .unwrap();
        write(&drm.join("card0-eDP-1/status"), "connected\n");
        write(&drm.join("card0-HDMI-A-1/status"), "disconnected\n");

        let devices = inspect_gpus_at(&pci, &drm);
        assert_eq!(devices.len(), 1, "audio function must be skipped: {:?}", devices);
        let dev = &devices[0];
        assert_eq!(dev.vendor, GpuVendor::Intel);
        assert_eq!(dev.driver.as_deref(), Some("i915"));
        assert_eq!(dev.drm_card.as_deref(), Some("card0"));
        assert_eq!(dev.connectors.len(), 2);
        assert!(dev.connectors.iter().any(|c| c.name == "eDP-1" && c.connected));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recommended_nvidia_package_parsing_prefers_recommended_line() {
        let out = "\
== /sys/devices/pci0000:00/0000:01:00.0 ==
modalias : pci:v000010DEd00001F15sv000010DEsd00001234
vendor   : NVIDIA Corporation
driver   : nvidia-driver-535 - distro non-free
driver   : nvidia-driver-580 - distro non-free recommended
driver   : xserver-xorg-video-nouveau - distro free builtin
";
        assert_eq!(
            parse_recommended_nvidia_package(out).as_deref(),
            Some("nvidia-driver-580")
        );
        assert_eq!(parse_recommended_nvidia_package("driver   : nouveau\n"), None);
    }
}
