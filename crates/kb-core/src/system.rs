use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DisplayServer {
    Wayland,
    X11,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DesktopEnvironment {
    Hyprland,
    Gnome,
    KdePlasma,
    Sway,
    Xfce,
    Cinnamon,
    Other(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackageManager {
    Apt,
    Dnf,
    Pacman,
    Zypper,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineProfile {
    pub manufacturer: String,
    pub model: String,
    pub product_sku: String,
    pub board_name: String,
    pub bios_version: String,
    pub distro_id: String,
    pub distro_name: String,
    pub distro_version: String,
    pub kernel_release: String,
    pub display_server: DisplayServer,
    pub desktop_environment: DesktopEnvironment,
    pub package_manager: PackageManager,
    pub chassis_type: String,
    pub is_convertible: bool,
    pub detected_capabilities: DetectedCapabilities,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DetectedCapabilities {
    pub has_touchscreen: bool,
    pub has_touchpad: bool,
    pub has_tablet_switch: bool,
    pub has_fingerprint_usb: bool,
    pub fingerprint_usb_ids: Vec<String>,
    pub has_webcam: bool,
    pub has_ir_camera_candidate: bool,
    pub has_privacy_screen_drm: bool,
    pub has_kbd_backlight: bool,
    pub has_wifi: bool,
    pub has_bluetooth: bool,
    pub audio_codecs: Vec<String>,
}

pub fn read_sysfs_trimmed(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn run_cmd_capture(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        None
    }
}

pub fn detect_machine_profile() -> MachineProfile {
    let manufacturer = read_sysfs_trimmed("/sys/class/dmi/id/sys_vendor")
        .unwrap_or_else(|| "Unknown".to_string());
    let model = read_sysfs_trimmed("/sys/class/dmi/id/product_name")
        .unwrap_or_else(|| "Unknown Linux PC".to_string());
    let product_sku =
        read_sysfs_trimmed("/sys/class/dmi/id/product_sku").unwrap_or_default();
    let board_name =
        read_sysfs_trimmed("/sys/class/dmi/id/board_name").unwrap_or_default();
    let bios_version =
        read_sysfs_trimmed("/sys/class/dmi/id/bios_version").unwrap_or_default();
    let chassis_type =
        read_sysfs_trimmed("/sys/class/dmi/id/chassis_type").unwrap_or_default();

    let os_rel = parse_os_release("/etc/os-release");
    let distro_id = os_rel.get("ID").cloned().unwrap_or_else(|| "linux".to_string());
    let distro_like = os_rel.get("ID_LIKE").cloned().unwrap_or_default();
    let distro_name = os_rel
        .get("PRETTY_NAME")
        .or_else(|| os_rel.get("NAME"))
        .cloned()
        .unwrap_or_else(|| "Linux".to_string());
    let distro_version = os_rel.get("VERSION_ID").cloned().unwrap_or_default();

    let kernel_release = read_sysfs_trimmed("/proc/sys/kernel/osrelease")
        .or_else(|| run_cmd_capture("uname", &["-r"]).map(|s| s.trim().to_string()))
        .unwrap_or_else(|| "unknown".to_string());

    let display_server = detect_display_server();
    let desktop_environment = detect_desktop_environment();
    let package_manager = detect_package_manager(&distro_id, &distro_like);
    let detected_capabilities = scan_capabilities();

    // DMI chassis types 30 (Tablet), 31 (Convertible), 32 (Detachable) or x360/Yoga/2-in-1 + tablet switch
    let is_convertible = matches!(chassis_type.as_str(), "30" | "31" | "32")
        || model.to_lowercase().contains("x360")
        || model.to_lowercase().contains("yoga")
        || model.to_lowercase().contains("2-in-1")
        || detected_capabilities.has_tablet_switch;

    MachineProfile {
        manufacturer,
        model,
        product_sku,
        board_name,
        bios_version,
        distro_id,
        distro_name,
        distro_version,
        kernel_release,
        display_server,
        desktop_environment,
        package_manager,
        chassis_type,
        is_convertible,
        detected_capabilities,
    }
}

fn parse_os_release(path: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string(path) else {
        return map;
    };
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let clean_v = v.trim().trim_matches('"').to_string();
            map.insert(k.trim().to_string(), clean_v);
        }
    }
    map
}

fn detect_display_server() -> DisplayServer {
    if std::env::var("WAYLAND_DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
    {
        DisplayServer::Wayland
    } else if std::env::var("DISPLAY").is_ok()
        || std::env::var("XDG_SESSION_TYPE")
            .map(|v| v.eq_ignore_ascii_case("x11"))
            .unwrap_or(false)
    {
        DisplayServer::X11
    } else {
        DisplayServer::Unknown
    }
}

fn detect_desktop_environment() -> DesktopEnvironment {
    if std::env::var("HYPRLAND_INSTANCE_SIGNATURE").is_ok() {
        return DesktopEnvironment::Hyprland;
    }
    if std::env::var("SWAYSOCK").is_ok() {
        return DesktopEnvironment::Sway;
    }
    let raw = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
        .unwrap_or_default();
    let lower = raw.to_lowercase();
    if lower.contains("hyprland") {
        DesktopEnvironment::Hyprland
    } else if lower.contains("gnome") || lower.contains("ubuntu") {
        DesktopEnvironment::Gnome
    } else if lower.contains("kde") || lower.contains("plasma") {
        DesktopEnvironment::KdePlasma
    } else if lower.contains("sway") {
        DesktopEnvironment::Sway
    } else if lower.contains("xfce") {
        DesktopEnvironment::Xfce
    } else if lower.contains("cinnamon") {
        DesktopEnvironment::Cinnamon
    } else if raw.is_empty() {
        DesktopEnvironment::Other("unknown".to_string())
    } else {
        DesktopEnvironment::Other(raw)
    }
}

fn detect_package_manager(distro_id: &str, distro_like: &str) -> PackageManager {
    let combined = format!("{distro_id} {distro_like}").to_lowercase();
    if Path::new("/usr/bin/apt-get").exists()
        || combined.contains("debian")
        || combined.contains("ubuntu")
        || matches!(distro_id, "ubuntu" | "debian" | "linuxmint" | "pop")
    {
        PackageManager::Apt
    } else if Path::new("/usr/bin/dnf").exists()
        || Path::new("/usr/bin/dnf5").exists()
        || combined.contains("fedora")
        || combined.contains("rhel")
    {
        PackageManager::Dnf
    } else if Path::new("/usr/bin/pacman").exists()
        || combined.contains("arch")
        || matches!(distro_id, "arch" | "cachyos" | "manjaro" | "endeavouros" | "ryoku")
    {
        PackageManager::Pacman
    } else if Path::new("/usr/bin/zypper").exists() || combined.contains("suse") {
        PackageManager::Zypper
    } else {
        PackageManager::Unknown
    }
}

fn scan_capabilities() -> DetectedCapabilities {
    let mut caps = DetectedCapabilities::default();

    // Input capabilities from sysfs (readable without root)
    if let Ok(entries) = fs::read_dir("/sys/class/input") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("event") {
                continue;
            }
            let dev_dir = entry.path().join("device");
            let dev_name = read_sysfs_trimmed(dev_dir.join("name"))
                .unwrap_or_default()
                .to_lowercase();
            let sw_cap = read_sysfs_trimmed(dev_dir.join("capabilities/sw")).unwrap_or_default();
            if dev_name.contains("touchpad") || dev_name.contains("glidepoint") {
                caps.has_touchpad = true;
            }
            if dev_name.contains("finger") || dev_name.contains("touchscreen") {
                caps.has_touchscreen = true;
            }
            // SW_TABLET_MODE is bit 1 (0x02) in capabilities/sw
            if let Ok(sw_val) = u64::from_str_radix(sw_cap.trim(), 16) {
                if (sw_val & (1 << 1)) != 0 {
                    caps.has_tablet_switch = true;
                }
            }
        }
    }

    // USB fingerprint readers by known vendor IDs (Validity 138a, Synaptics 06cb, Goodix 27c6, Elan 04f3, FPC 10a5)
    if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
        for entry in entries.flatten() {
            let p = entry.path();
            let Some(vid) = read_sysfs_trimmed(p.join("idVendor")) else {
                continue;
            };
            let Some(pid) = read_sysfs_trimmed(p.join("idProduct")) else {
                continue;
            };
            let id_pair = format!("{}:{}", vid.to_lowercase(), pid.to_lowercase());
            let product = read_sysfs_trimmed(p.join("product"))
                .unwrap_or_default()
                .to_lowercase();
            let is_fp = matches!(vid.to_lowercase().as_str(), "138a" | "27c6" | "10a5" | "1c7a")
                || (vid.eq_ignore_ascii_case("06cb") && product.contains("finger"))
                || (vid.eq_ignore_ascii_case("04f3") && product.contains("finger"))
                || product.contains("fingerprint")
                || product.contains("biometric");
            if is_fp && !caps.fingerprint_usb_ids.contains(&id_pair) {
                caps.has_fingerprint_usb = true;
                caps.fingerprint_usb_ids.push(id_pair);
            }
        }
    }

    // Video4Linux cameras
    let mut video_count = 0usize;
    if let Ok(entries) = fs::read_dir("/sys/class/video4linux") {
        for entry in entries.flatten() {
            video_count += 1;
            let name = read_sysfs_trimmed(entry.path().join("name"))
                .unwrap_or_default()
                .to_lowercase();
            if name.contains("ir") || name.contains("infrared") {
                caps.has_ir_camera_candidate = true;
            }
        }
    }
    caps.has_webcam = video_count > 0;
    // Many dual-node UVC HP/ThinkPad/Dell cameras expose 4 video nodes (RGB + metadata + IR + IR metadata)
    if video_count >= 4 {
        caps.has_ir_camera_candidate = true;
    }

    // DRM privacy screen
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.join("privacy_screen_sw_state").exists()
                || p.join("privacy_screen_hw_state").exists()
            {
                caps.has_privacy_screen_drm = true;
            }
        }
    }

    // Keyboard backlight LEDs
    if let Ok(entries) = fs::read_dir("/sys/class/leds") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.contains("kbd_backlight") {
                caps.has_kbd_backlight = true;
            }
        }
    }

    // Wi-Fi & Bluetooth
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for entry in entries.flatten() {
            if entry.path().join("wireless").exists() {
                caps.has_wifi = true;
            }
        }
    }
    caps.has_bluetooth = Path::new("/sys/class/bluetooth").exists()
        && fs::read_dir("/sys/class/bluetooth")
            .map(|mut d| d.next().is_some())
            .unwrap_or(false);

    // ALSA codecs
    if let Ok(entries) = fs::read_dir("/proc/asound") {
        for entry in entries.flatten() {
            let p = entry.path();
            if !entry.file_name().to_string_lossy().starts_with("card") {
                continue;
            }
            if let Ok(files) = fs::read_dir(&p) {
                for f in files.flatten() {
                    if f.file_name().to_string_lossy().starts_with("codec#") {
                        if let Ok(text) = fs::read_to_string(f.path()) {
                            for line in text.lines() {
                                if let Some(rest) = line.strip_prefix("Codec:") {
                                    caps.audio_codecs.push(rest.trim().to_string());
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    caps
}

/// Maps logical capability package names to distribution-specific package names.
///
/// This mapping is the allowlist the privileged helper installs from, so it
/// stays a closed table plus one tightly validated dynamic form: concrete
/// Ubuntu NVIDIA driver branches (`nvidia-driver-<digits>`, as recommended by
/// `ubuntu-drivers`) resolve to themselves on Apt systems only. Anything else
/// unknown returns `None` and the install fails honestly.
pub fn map_package_name(pm: &PackageManager, logical: &str) -> Option<Vec<String>> {
    fn owned(names: &[&str]) -> Option<Vec<String>> {
        Some(names.iter().map(|s| s.to_string()).collect())
    }

    if *pm == PackageManager::Apt {
        if let Some(branch) = logical.strip_prefix("nvidia-driver-") {
            if !branch.is_empty() && branch.bytes().all(|b| b.is_ascii_digit()) {
                return Some(vec![logical.to_string()]);
            }
        }
    }

    match (pm, logical) {
        (PackageManager::Apt, "fprintd") => owned(&["fprintd", "libpam-fprintd"]),
        (PackageManager::Dnf, "fprintd") => owned(&["fprintd", "fprintd-pam"]),
        (PackageManager::Pacman, "fprintd") => owned(&["fprintd"]),
        (PackageManager::Zypper, "fprintd") => owned(&["fprintd", "fprintd-pam"]),

        (PackageManager::Apt, "alsa-tools") => owned(&["alsa-utils", "alsa-tools"]),
        (PackageManager::Dnf, "alsa-tools") => owned(&["alsa-utils", "alsa-tools"]),
        (PackageManager::Pacman, "alsa-tools") => owned(&["alsa-utils", "alsa-tools"]),
        (PackageManager::Zypper, "alsa-tools") => owned(&["alsa-utils", "alsa-tools"]),

        (PackageManager::Apt, "v4l-utils") => owned(&["v4l-utils"]),
        (PackageManager::Dnf, "v4l-utils") => owned(&["v4l-utils"]),
        (PackageManager::Pacman, "v4l-utils") => owned(&["v4l-utils"]),
        (PackageManager::Zypper, "v4l-utils") => owned(&["v4l-utils"]),

        (PackageManager::Apt, "iio-sensor-proxy") => owned(&["iio-sensor-proxy"]),
        (PackageManager::Dnf, "iio-sensor-proxy") => owned(&["iio-sensor-proxy"]),
        (PackageManager::Pacman, "iio-sensor-proxy") => owned(&["iio-sensor-proxy"]),
        (PackageManager::Zypper, "iio-sensor-proxy") => owned(&["iio-sensor-proxy"]),

        (PackageManager::Apt, "linux-firmware") => owned(&["linux-firmware"]),
        (PackageManager::Dnf, "linux-firmware") => owned(&["linux-firmware"]),
        (PackageManager::Pacman, "linux-firmware") => owned(&["linux-firmware"]),
        (PackageManager::Zypper, "linux-firmware") => owned(&["kernel-firmware"]),

        (PackageManager::Apt, "sof-firmware") => owned(&["firmware-sof-signed"]),
        (PackageManager::Dnf, "sof-firmware") => owned(&["alsa-sof-firmware"]),
        (PackageManager::Pacman, "sof-firmware") => owned(&["sof-firmware"]),
        (PackageManager::Zypper, "sof-firmware") => owned(&["sof-firmware"]),

        // Proprietary NVIDIA driver. The generic logical name exists for
        // Debian (metapackage) and Fedora-with-RPM-Fusion (akmod-nvidia);
        // Ubuntu normally arrives as a concrete `nvidia-driver-<branch>`
        // from `ubuntu-drivers`, handled above.
        (PackageManager::Apt, "nvidia-driver") => owned(&["nvidia-driver"]),
        (PackageManager::Dnf, "nvidia-driver") => owned(&["akmod-nvidia"]),

        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_branch_names_resolve_only_as_validated_apt_packages() {
        assert_eq!(
            map_package_name(&PackageManager::Apt, "nvidia-driver-580"),
            Some(vec!["nvidia-driver-580".to_string()])
        );
        // Injection-shaped or malformed branch names must not pass through.
        assert_eq!(map_package_name(&PackageManager::Apt, "nvidia-driver-580;rm -rf /"), None);
        assert_eq!(map_package_name(&PackageManager::Apt, "nvidia-driver-"), None);
        assert_eq!(map_package_name(&PackageManager::Apt, "nvidia-driver-x"), None);
        // Concrete branches are an Apt/Ubuntu concept; other managers do not
        // get the passthrough.
        assert_eq!(map_package_name(&PackageManager::Dnf, "nvidia-driver-580"), None);
        assert_eq!(
            map_package_name(&PackageManager::Dnf, "nvidia-driver"),
            Some(vec!["akmod-nvidia".to_string()])
        );
    }
}
