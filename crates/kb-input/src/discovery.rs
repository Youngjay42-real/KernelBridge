use crate::sysfs_input::{enumerate_input_devices, keycode_name};
use evdev::{Device, EventType, InputEventKind};
use kb_core::{run_privileged_command, PrivilegedCommand};
use serde::{Deserialize, Serialize};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredButtonEvent {
    pub device_path: String,
    pub device_name: String,
    pub phys: String,
    pub bustype: String,
    pub vendor: String,
    pub product: String,
    pub event_type: String, // "EV_KEY" | "EV_SW"
    pub keycode_num: u16,
    pub keycode_name: String,
    pub scancode_hex: Option<String>,
    pub value: i32,
    pub diagnosis_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryOutcome {
    pub captured: bool,
    pub method: String, // "direct_evdev" | "privileged_evdev" | "none"
    pub events: Vec<DiscoveredButtonEvent>,
    pub summary: String,
    pub actionable_next_step: String,
}

/// Captures real physical button events during an explicit user-triggered discovery session.
/// Never stores ordinary keystroke history.
pub fn discover_button_press(timeout_ms: u64, allow_privileged: bool) -> DiscoveryOutcome {
    let devices = enumerate_input_devices();
    let readable_paths: Vec<_> = devices
        .iter()
        .filter(|d| d.readable_by_user)
        .collect();

    if !readable_paths.is_empty() && readable_paths.len() == devices.len() {
        if let Ok(events) = capture_direct_evdev(timeout_ms) {
            return build_outcome("direct_evdev", events);
        }
    }

    if allow_privileged {
        match run_privileged_command(&PrivilegedCommand::CaptureEvdevBurst { timeout_ms }) {
            Ok(resp) if resp.ok => {
                let events: Vec<DiscoveredButtonEvent> =
                    serde_json::from_value(resp.data).unwrap_or_default();
                return build_outcome("privileged_evdev", events);
            }
            Ok(resp) => {
                return DiscoveryOutcome {
                    captured: false,
                    method: "privileged_evdev".to_string(),
                    events: Vec::new(),
                    summary: resp.message,
                    actionable_next_step: "Verify Polkit authorization or retry button discovery."
                        .to_string(),
                };
            }
            Err(e) => {
                return DiscoveryOutcome {
                    captured: false,
                    method: "none".to_string(),
                    events: Vec::new(),
                    summary: format!(
                        "Could not open kernel /dev/input/event* nodes directly (user is not in `input` group), and privileged capture returned: {e}"
                    ),
                    actionable_next_step:
                        "Authorize KernelBridge privileged discovery when prompted, or test mapped keys directly in Special Keys Studio."
                            .to_string(),
                };
            }
        }
    }

    // Try direct evdev on whichever nodes ARE readable
    if !readable_paths.is_empty() {
        if let Ok(events) = capture_direct_evdev(timeout_ms) {
            return build_outcome("direct_evdev", events);
        }
    }

    DiscoveryOutcome {
        captured: false,
        method: "none".to_string(),
        events: Vec::new(),
        summary: "User account lacks direct read access to /dev/input/event* (root:input 0660).".to_string(),
        actionable_next_step: "Run discovery with Polkit authorization so kernelbridge-repaird can inspect all evdev, WMI, and HID nodes.".to_string(),
    }
}

fn build_outcome(method: &str, events: Vec<DiscoveredButtonEvent>) -> DiscoveryOutcome {
    if events.is_empty() {
        return DiscoveryOutcome {
            captured: false,
            method: method.to_string(),
            events,
            summary: "No kernel evdev events were emitted during the capture window.".to_string(),
            actionable_next_step: "If you pressed a physical button and no evdev event appeared on any detected input node, inspect the laptop's platform ACPI/WMI/HID driver and its model-specific kernel parameters.".to_string(),
        };
    }

    let first = &events[0];
    let has_unknown = events.iter().any(|e| e.keycode_name == "KEY_UNKNOWN" || e.keycode_num == 240);
    let actionable_next_step = if has_unknown {
        format!(
            "Hardware emitted scancode {} on `{}` as KEY_UNKNOWN. KernelBridge can write a udev hwdb scancode-to-keycode repair rule.",
            first.scancode_hex.as_deref().unwrap_or("unknown"),
            first.device_name
        )
    } else {
        format!(
            "Kernel emitted `{}` from `{}`. If nothing happened on screen, the desktop environment has no handler or needs a key remap.",
            first.keycode_name, first.device_name
        )
    };

    DiscoveryOutcome {
        captured: true,
        method: method.to_string(),
        summary: format!(
            "Captured {} kernel event(s) from `{}` ({})",
            events.len(),
            first.device_name,
            first.keycode_name
        ),
        events,
        actionable_next_step,
    }
}

fn capture_direct_evdev(timeout_ms: u64) -> anyhow::Result<Vec<DiscoveredButtonEvent>> {
    let mut open_devs: Vec<(String, Device)> = Vec::new();
    for info in enumerate_input_devices() {
        if !info.readable_by_user {
            continue;
        }
        if let Ok(dev) = Device::open(&info.path) {
            // Set nonblocking
            let fd = dev.as_raw_fd();
            unsafe {
                let flags = libc_fcntl_getfl(fd);
                if flags >= 0 {
                    libc_fcntl_setfl(fd, flags | 0o4000 /* O_NONBLOCK */);
                }
            }
            open_devs.push((info.path, dev));
        }
    }

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.min(15_000));
    let mut captured = Vec::new();
    let mut last_msc_scan: Option<String> = None;

    while Instant::now() < deadline {
        for (path, dev) in &mut open_devs {
            let dev_name = dev.name().unwrap_or("unknown").to_string();
            let phys = dev.physical_path().unwrap_or("").to_string();
            let id = dev.input_id();
            if let Ok(iter) = dev.fetch_events() {
                for ev in iter {
                    match ev.kind() {
                        InputEventKind::Misc(msc) if msc == evdev::MiscType::MSC_SCAN => {
                            last_msc_scan = Some(format!("0x{:x}", ev.value() as u32));
                        }
                        InputEventKind::Key(key) if ev.value() == 1 => {
                            let code = key.code();
                            let kname = keycode_name(code);
                            let hint = if code == 240 {
                                "Unmapped scancode (KEY_UNKNOWN) — fixable via udev hwdb"
                            } else {
                                "Kernel event received — check desktop shortcut or remap action"
                            };
                            captured.push(DiscoveredButtonEvent {
                                device_path: path.clone(),
                                device_name: dev_name.clone(),
                                phys: phys.clone(),
                                bustype: format!("{:?}", id.bus_type()),
                                vendor: format!("{:04x}", id.vendor()),
                                product: format!("{:04x}", id.product()),
                                event_type: "EV_KEY".to_string(),
                                keycode_num: code,
                                keycode_name: kname,
                                scancode_hex: last_msc_scan.take(),
                                value: ev.value(),
                                diagnosis_hint: hint.to_string(),
                            });
                        }
                        InputEventKind::Switch(sw) => {
                            captured.push(DiscoveredButtonEvent {
                                device_path: path.clone(),
                                device_name: dev_name.clone(),
                                phys: phys.clone(),
                                bustype: format!("{:?}", id.bus_type()),
                                vendor: format!("{:04x}", id.vendor()),
                                product: format!("{:04x}", id.product()),
                                event_type: format!("{:?}", EventType::SWITCH),
                                keycode_num: sw.0,
                                keycode_name: format!("{sw:?}"),
                                scancode_hex: None,
                                value: ev.value(),
                                diagnosis_hint: "Convertible switch state changed".to_string(),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        if !captured.is_empty() {
            // Brief settle window to catch paired key/scancode events, then return
            std::thread::sleep(Duration::from_millis(80));
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    Ok(captured)
}

unsafe fn libc_fcntl_getfl(fd: i32) -> i32 {
    nix::libc::fcntl(fd, nix::libc::F_GETFL)
}

unsafe fn libc_fcntl_setfl(fd: i32, flags: i32) -> i32 {
    nix::libc::fcntl(fd, nix::libc::F_SETFL, flags)
}
