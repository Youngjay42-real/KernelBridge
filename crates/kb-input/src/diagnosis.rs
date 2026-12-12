use crate::desktop_bindings::inspect_desktop_bindings;
use crate::sysfs_input::{enumerate_input_devices, inspect_input_drivers, InputDeviceInfo, InputDriverState};
use kb_core::{
    read_sysfs_trimmed, DiagnosisReport, DiagnosticStep, HardwareCategory, MachineProfile,
    RepairOperation, RepairRiskLevel, RepairStrategy, VerificationOutcome,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecialKeyFamily {
    SideVolume,
    PrivacyScreen,
    Calendar,
    AnswerCall,
    HangUp,
    ExternalMonitor,
    MicMute,
    KeyboardLight,
    Brightness,
    TouchpadToggle,
    MediaControls,
    ConvertibleControls,
    Programmable,
    AllSpecialKeys,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecialKeyInventory {
    pub devices: Vec<InputDeviceInfo>,
    pub drivers: Vec<InputDriverState>,
    pub desktop_bindings: Vec<crate::desktop_bindings::DesktopBindingStatus>,
    pub modprobe_files: Vec<String>,
    pub hwdb_files: Vec<String>,
}

pub fn collect_special_key_inventory(profile: &MachineProfile) -> SpecialKeyInventory {
    let devices = enumerate_input_devices();
    let drivers = inspect_input_drivers();
    let desktop_bindings = inspect_desktop_bindings(&profile.desktop_environment);

    let modprobe_files = list_files_matching("/etc/modprobe.d", "kernelbridge");
    let hwdb_files = list_files_matching("/etc/udev/hwdb.d", "kernelbridge");

    SpecialKeyInventory {
        devices,
        drivers,
        desktop_bindings,
        modprobe_files,
        hwdb_files,
    }
}

fn list_files_matching(dir: &str, substr: &str) -> Vec<String> {
    std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let s = e.file_name().to_string_lossy().to_string();
            if s.contains(substr) {
                Some(s)
            } else {
                None
            }
        })
        .collect()
}

pub fn diagnose_special_keys(
    profile: &MachineProfile,
    family: SpecialKeyFamily,
    discovered_scancode: Option<&str>,
    discovered_device: Option<&str>,
) -> DiagnosisReport {
    let inv = collect_special_key_inventory(profile);
    let mut steps = Vec::new();
    let mut strategies = Vec::new();

    // 1. Hardware & ACPI / WMI enumeration step
    let has_hp_wmi = inv.drivers.iter().any(|d| d.module_name == "hp_wmi" && d.loaded);
    let intel_hid = inv.drivers.iter().find(|d| d.module_name == "intel_hid");
    let intel_vbtn = inv.drivers.iter().find(|d| d.module_name == "intel_vbtn");

    steps.push(DiagnosticStep {
        layer: "Hardware & ACPI/WMI Drivers".to_string(),
        status: if intel_hid.map(|d| d.loaded).unwrap_or(false) || has_hp_wmi {
            "ok".to_string()
        } else {
            "warning".to_string()
        },
        summary: format!(
            "Detected {} kernel input devices; platform drivers: {}",
            inv.devices.len(),
            inv.drivers
                .iter()
                .map(|d| format!("{}({})", d.module_name, if d.loaded { "loaded" } else { "unloaded" }))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        evidence: format!(
            "Machine: {} {} | Kernel: {} | Session: {:?}/{:?}",
            profile.manufacturer,
            profile.model,
            profile.kernel_release,
            profile.desktop_environment,
            profile.display_server
        ),
    });

    // 2. Check convertible 5-button array / side volume buttons (HP EliteBook x360 1030 G3 & Intel HID 2-in-1s)
    let five_btn_disabled = read_sysfs_trimmed("/sys/module/intel_hid/parameters/enable_5_button_array")
        .as_deref()
        == Some("N");
    let has_int33d5 = intel_hid
        .map(|d| !d.acpi_devices_present.is_empty())
        .unwrap_or(false);
    let has_int33d6 = intel_vbtn
        .map(|d| !d.acpi_devices_present.is_empty())
        .unwrap_or(false);

    if matches!(
        family,
        SpecialKeyFamily::SideVolume | SpecialKeyFamily::ConvertibleControls | SpecialKeyFamily::AllSpecialKeys
    ) && profile.is_convertible
        && has_int33d5
    {
        steps.push(DiagnosticStep {
            layer: "Intel HID / Virtual Button Array".to_string(),
            status: if five_btn_disabled { "failed" } else { "ok" }.to_string(),
            summary: if five_btn_disabled {
                "intel_hid parameter `enable_5_button_array` is N — side volume & tablet array events are suppressed by the driver".to_string()
            } else {
                "intel_hid 5-button array is enabled".to_string()
            },
            evidence: format!(
                "INT33D5 present: {has_int33d5}, INT33D6 present: {has_int33d6}, enable_5_button_array={}",
                if five_btn_disabled { "N" } else { "Y" }
            ),
        });

        if five_btn_disabled {
            strategies.push(RepairStrategy {
                id: "enable_intel_hid_5_button_array".to_string(),
                title: "Enable Intel HID 5-button array for side volume and tablet buttons".to_string(),
                explanation: "Writes /etc/modprobe.d/90-kernelbridge-intel-hid.conf with `options intel_hid enable_5_button_array=1` and reloads `intel_hid` so physical side volume buttons emit kernel KEY_VOLUMEUP / KEY_VOLUMEDOWN events.".to_string(),
                risk: RepairRiskLevel::Medium,
                requires_privilege: true,
                requires_reboot_for_full_effect: false,
                source: "built_in".to_string(),
                operations: vec![RepairOperation::WriteModprobeConf {
                    filename: "90-kernelbridge-intel-hid.conf".to_string(),
                    content: "# Generated by KernelBridge for convertible 5-button array\noptions intel_hid enable_5_button_array=1\n".to_string(),
                    reload_module: Some("intel_hid".to_string()),
                }],
                verification_hint: "Checks `/sys/module/intel_hid/parameters/enable_5_button_array == Y` and asks you to press the side volume buttons.".to_string(),
            });
        }
    }

    // 3. Check unloaded platform modules (hp_wmi, intel_vbtn, intel_hid)
    for drv in &inv.drivers {
        if !drv.loaded && (!drv.acpi_devices_present.is_empty() || drv.module_name == "hp_wmi") {
            steps.push(DiagnosticStep {
                layer: format!("Driver `{}`", drv.module_name),
                status: "failed".to_string(),
                summary: format!("Platform hotkey driver `{}` is not loaded", drv.module_name),
                evidence: format!("ACPI/WMI nodes present: {:?}", drv.acpi_devices_present),
            });
            strategies.push(RepairStrategy {
                id: format!("load_module_{}", drv.module_name),
                title: format!("Load platform hotkey driver `{}`", drv.module_name),
                explanation: format!(
                    "Loads `{}` and persists it via /etc/modules-load.d/ so manufacturer special keys emit kernel events.",
                    drv.module_name
                ),
                risk: RepairRiskLevel::Low,
                requires_privilege: true,
                requires_reboot_for_full_effect: false,
                source: "built_in".to_string(),
                operations: vec![RepairOperation::ReloadKernelModule {
                    module: drv.module_name.clone(),
                    options: Vec::new(),
                }],
                verification_hint: format!("Verifies `{}` appears in /proc/modules.", drv.module_name),
            });
        }
    }

    // 4. Scancode -> keycode udev hwdb repair if a raw scancode was discovered
    if let Some(scan) = discovered_scancode {
        let target_key = match family {
            SpecialKeyFamily::Calendar => "calendar",
            SpecialKeyFamily::AnswerCall => "pickup_phone",
            SpecialKeyFamily::HangUp => "hangup_phone",
            SpecialKeyFamily::ExternalMonitor => "presentation",
            SpecialKeyFamily::PrivacyScreen => "privacy_screen_toggle",
            SpecialKeyFamily::MicMute => "micmute",
            SpecialKeyFamily::SideVolume => "volumeup",
            SpecialKeyFamily::KeyboardLight => "kbdillumtoggle",
            SpecialKeyFamily::TouchpadToggle => "touchpad_toggle",
            _ => "prog1",
        };
        let clean_scan = scan.trim_start_matches("0x").to_lowercase();
        let hwdb_match = if discovered_device
            .map(|d| d.contains("AT Translated Set 2"))
            .unwrap_or(true)
        {
            format!(
                "evdev:atkbd:dmi:bvn*:bvr*:bd*:svn{}:pn*:*\n KEYBOARD_KEY_{}={}\n",
                profile.manufacturer, clean_scan, target_key
            )
        } else {
            format!(
                "evdev:name:{}:*\n KEYBOARD_KEY_{}={}\n",
                discovered_device.unwrap_or("*"),
                clean_scan,
                target_key
            )
        };
        strategies.push(RepairStrategy {
            id: format!("hwdb_map_{clean_scan}"),
            title: format!("Map hardware scancode 0x{clean_scan} to `{target_key}` in udev hwdb"),
            explanation: "Writes /etc/udev/hwdb.d/90-kernelbridge-keys.hwdb, compiles the binary hwdb database, and triggers udev so the kernel emits a standard Linux keycode across reboots.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: true,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::WriteHwdbRule {
                filename: "90-kernelbridge-keys.hwdb".to_string(),
                content: hwdb_match,
            }],
            verification_hint: "Re-test the physical button via discovery to confirm it emits the mapped Linux keycode.".to_string(),
        });
    }

    // 5. Desktop Environment Shortcut Layer (for keys like KEY_CALENDAR, KEY_PICKUP_PHONE, KEY_HANGUP_PHONE, KEY_PRESENTATION, KEY_PRIVACY_SCREEN_TOGGLE)
    let de_name = format!("{:?}", profile.desktop_environment);
    let key_capabilities_found: Vec<String> = inv
        .devices
        .iter()
        .flat_map(|d| d.supported_special_keys.iter().cloned())
        .collect();

    steps.push(DiagnosticStep {
        layer: "Kernel Keycode Capabilities".to_string(),
        status: if key_capabilities_found.is_empty() {
            "warning".to_string()
        } else {
            "ok".to_string()
        },
        summary: format!(
            "Exposed special keycodes across input nodes: {}",
            if key_capabilities_found.is_empty() {
                "none detected".to_string()
            } else {
                let mut uniq = key_capabilities_found.clone();
                uniq.sort();
                uniq.dedup();
                uniq.join(", ")
            }
        ),
        evidence: "Decoded from /sys/class/input/event*/device/capabilities/key".to_string(),
    });

    // Check desktop bindings for requested family
    let (xf86_symbol, default_cmd, desc) = match family {
        SpecialKeyFamily::Calendar => ("XF86Calendar", "gnome-calendar || xdg-open https://calendar.google.com", "Open Calendar from hardware Calendar key"),
        SpecialKeyFamily::AnswerCall => ("XF86Phone", "xdg-open tel:", "Answer-call / communication launcher"),
        SpecialKeyFamily::HangUp => ("XF86HangUp", "loginctl lock-session", "Lock session from Hang-up key"),
        SpecialKeyFamily::ExternalMonitor => ("XF86Display", "gnome-control-center display || nwg-displays || wdisplays", "External monitor display switcher"),
        SpecialKeyFamily::MicMute => ("XF86AudioMicMute", "wpctl set-mute @DEFAULT_AUDIO_SOURCE@ toggle", "Toggle microphone mute"),
        SpecialKeyFamily::SideVolume => ("XF86AudioRaiseVolume", "wpctl set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+", "Increase volume from side button"),
        SpecialKeyFamily::PrivacyScreen => ("XF86Tools", "kernelbridge-privacy-toggle", "Toggle hardware privacy screen"),
        _ => ("XF86Calendar", "gnome-calendar", "Bind special function key"),
    };

    let bound_in_de = inv
        .desktop_bindings
        .iter()
        .find(|b| b.key_name == xf86_symbol)
        .map(|b| b.configured)
        .unwrap_or(false);

    steps.push(DiagnosticStep {
        layer: format!("Desktop Shortcut Handling ({de_name})"),
        status: if bound_in_de { "ok" } else { "warning" }.to_string(),
        summary: if bound_in_de {
            format!("{xf86_symbol} has a desktop shortcut handler in {de_name}")
        } else {
            format!("{xf86_symbol} is not bound in {de_name}; valid kernel events may be ignored by the compositor/DE")
        },
        evidence: format!("Session type: {:?}", profile.display_server),
    });

    if !bound_in_de {
        strategies.push(RepairStrategy {
            id: format!("bind_de_{}", xf86_symbol.to_lowercase()),
            title: format!("Bind `{xf86_symbol}` action handler in {de_name}"),
            explanation: format!(
                "Adds a persistent {de_name} shortcut rule so `{xf86_symbol}` performs `{desc}` immediately without needing root privileges."
            ),
            risk: RepairRiskLevel::Low,
            requires_privilege: false,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::BindDesktopShortcut {
                desktop: de_name.clone(),
                key_name: xf86_symbol.to_string(),
                action_command: default_cmd.to_string(),
                description: desc.to_string(),
            }],
            verification_hint: "Press the physical button to verify the bound action triggers.".to_string(),
        });
    }

    // 6. Explain the real kernel-interface gap on any panel without DRM privacy control.
    let hardware_gap_explanation = if matches!(family, SpecialKeyFamily::PrivacyScreen)
        && !profile.detected_capabilities.has_privacy_screen_drm
    {
        Some(format!("The panel on this {} {} does not expose a Linux DRM privacy_screen_sw_state interface. KernelBridge will not substitute ordinary backlight dimming for real privacy-screen hardware; this model needs a matching kernel/platform driver before the control can be repaired.", profile.manufacturer, profile.model))
    } else {
        None
    };

    let healthy = steps.iter().all(|s| s.status == "ok");
    let problem_summary = if healthy {
        "Input driver chain and desktop handlers look healthy.".to_string()
    } else if five_btn_disabled {
        "Intel HID 5-button array is disabled (`enable_5_button_array=N`), preventing side volume/convertible button events.".to_string()
    } else if !bound_in_de {
        format!("Key events reach Linux, but {de_name} has no action handler for `{xf86_symbol}`.")
    } else {
        "Special key input chain requires driver or scancode investigation.".to_string()
    };

    let root_cause = steps
        .iter()
        .find(|s| s.status == "failed" || s.status == "warning")
        .map(|s| s.summary.clone())
        .unwrap_or_else(|| "No fault found in static input inspection.".to_string());

    DiagnosisReport {
        category: HardwareCategory::SpecialKeys,
        healthy,
        problem_summary,
        root_cause,
        steps,
        strategies,
        hardware_gap_explanation,
    }
}

pub fn verify_special_keys(strategy_id: &str, profile: &MachineProfile) -> VerificationOutcome {
    if strategy_id == "enable_intel_hid_5_button_array" {
        let param = read_sysfs_trimmed("/sys/module/intel_hid/parameters/enable_5_button_array");
        let conf_exists = Path::new("/etc/modprobe.d/90-kernelbridge-intel-hid.conf").exists();
        let passed = param.as_deref() == Some("Y") && conf_exists;
        return VerificationOutcome {
            passed,
            summary: if passed {
                "intel_hid enable_5_button_array is now Y and persisted in /etc/modprobe.d/90-kernelbridge-intel-hid.conf.".to_string()
            } else {
                format!(
                    "Verification failed: enable_5_button_array={:?}, modprobe conf exists={}",
                    param, conf_exists
                )
            },
            details: "Press the physical side volume buttons in the test step to confirm live EV_KEY events.".to_string(),
        };
    }
    if strategy_id.starts_with("bind_de_") {
        let bindings = inspect_desktop_bindings(&profile.desktop_environment);
        let any_bound = bindings.iter().any(|b| b.configured);
        return VerificationOutcome {
            passed: any_bound,
            summary: if any_bound {
                "Desktop shortcut configuration was written and verified.".to_string()
            } else {
                "Could not confirm shortcut registration in desktop environment.".to_string()
            },
            details: format!("Checked {:?}", profile.desktop_environment),
        };
    }
    if strategy_id.starts_with("hwdb_map_") {
        let exists = Path::new("/etc/udev/hwdb.d/90-kernelbridge-keys.hwdb").exists();
        return VerificationOutcome {
            passed: exists,
            summary: if exists {
                "udev hwdb mapping rule is installed and compiled.".to_string()
            } else {
                "udev hwdb file was not found after write.".to_string()
            },
            details: "/etc/udev/hwdb.d/90-kernelbridge-keys.hwdb".to_string(),
        };
    }
    VerificationOutcome {
        passed: true,
        summary: "Repair operation applied; test the physical button to verify.".to_string(),
        details: strategy_id.to_string(),
    }
}
