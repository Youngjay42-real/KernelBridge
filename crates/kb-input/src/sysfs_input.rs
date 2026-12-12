use kb_core::read_sysfs_trimmed;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputDeviceInfo {
    pub event_node: String,
    pub path: String,
    pub name: String,
    pub phys: String,
    pub bustype: String,
    pub vendor: String,
    pub product: String,
    pub version: String,
    pub readable_by_user: bool,
    pub supports_msc_scan: bool,
    pub supported_special_keys: Vec<String>,
    pub supported_switches: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputDriverState {
    pub module_name: String,
    pub loaded: bool,
    pub acpi_devices_present: Vec<String>,
    pub parameters: Vec<(String, String)>,
}

/// Verified Linux input-event-codes.h keycodes relevant to special hardware buttons.
pub fn special_keycode_table() -> &'static [(u16, &'static str)] {
    &[
        (113, "KEY_MUTE"),
        (114, "KEY_VOLUMEDOWN"),
        (115, "KEY_VOLUMEUP"),
        (148, "KEY_PROG1"),
        (149, "KEY_PROG2"),
        (153, "KEY_ROTATE_DISPLAY"),
        (163, "KEY_NEXTSONG"),
        (164, "KEY_PLAYPAUSE"),
        (165, "KEY_PREVIOUSSONG"),
        (166, "KEY_STOPCD"),
        (202, "KEY_PROG3"),
        (203, "KEY_PROG4"),
        (224, "KEY_BRIGHTNESSDOWN"),
        (225, "KEY_BRIGHTNESSUP"),
        (227, "KEY_SWITCHVIDEOMODE"),
        (228, "KEY_KBDILLUMTOGGLE"),
        (229, "KEY_KBDILLUMDOWN"),
        (230, "KEY_KBDILLUMUP"),
        (240, "KEY_UNKNOWN"),
        (245, "KEY_DISPLAY_OFF"),
        (248, "KEY_MICMUTE"),
        (0x18d, "KEY_CALENDAR"),
        (0x1a9, "KEY_PRESENTATION"),
        (0x1af, "KEY_DISPLAYTOGGLE"),
        (0x1bd, "KEY_PICKUP_PHONE"),
        (0x1be, "KEY_HANGUP_PHONE"),
        (0x212, "KEY_TOUCHPAD_TOGGLE"),
        (0x213, "KEY_TOUCHPAD_ON"),
        (0x214, "KEY_TOUCHPAD_OFF"),
        (0x231, "KEY_ROTATE_LOCK_TOGGLE"),
        (0x252, "KEY_EPRIVACY_SCREEN_ON"),
        (0x253, "KEY_EPRIVACY_SCREEN_OFF"),
        (0x279, "KEY_PRIVACY_SCREEN_TOGGLE"),
    ]
}

pub fn keycode_name(code: u16) -> String {
    special_keycode_table()
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, name)| (*name).to_string())
        .unwrap_or_else(|| format!("KEY_{code}"))
}

pub fn parse_key_bitmap_has_code(hex_words_str: &str, keycode: u16) -> bool {
    let words: Vec<u64> = hex_words_str
        .split_whitespace()
        .filter_map(|w| u64::from_str_radix(w, 16).ok())
        .collect();
    if words.is_empty() {
        return false;
    }
    // Linux sysfs prints bitmaps most-significant 64-bit word first on 64-bit kernels.
    let word_idx_from_lsb = (keycode as usize) / 64;
    let bit_idx = (keycode as usize) % 64;
    if word_idx_from_lsb >= words.len() {
        return false;
    }
    let vec_idx = words.len() - 1 - word_idx_from_lsb;
    (words[vec_idx] & (1u64 << bit_idx)) != 0
}

pub fn enumerate_input_devices() -> Vec<InputDeviceInfo> {
    let mut devices = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/input") else {
        return devices;
    };
    for entry in entries.flatten() {
        let node = entry.file_name().to_string_lossy().to_string();
        if !node.starts_with("event") {
            continue;
        }
        let dev_dir = entry.path().join("device");
        let name = read_sysfs_trimmed(dev_dir.join("name")).unwrap_or_else(|| node.clone());
        let phys = read_sysfs_trimmed(dev_dir.join("phys")).unwrap_or_default();
        let bustype = read_sysfs_trimmed(dev_dir.join("id/bustype")).unwrap_or_default();
        let vendor = read_sysfs_trimmed(dev_dir.join("id/vendor")).unwrap_or_default();
        let product = read_sysfs_trimmed(dev_dir.join("id/product")).unwrap_or_default();
        let version = read_sysfs_trimmed(dev_dir.join("id/version")).unwrap_or_default();
        let path = format!("/dev/input/{node}");
        let readable_by_user = fs::OpenOptions::new().read(true).open(&path).is_ok();

        let msc_hex = read_sysfs_trimmed(dev_dir.join("capabilities/msc")).unwrap_or_default();
        let supports_msc_scan = u64::from_str_radix(msc_hex.trim(), 16)
            .map(|v| (v & (1 << 4)) != 0)
            .unwrap_or(false);

        let key_hex = read_sysfs_trimmed(dev_dir.join("capabilities/key")).unwrap_or_default();
        let mut supported_special_keys = Vec::new();
        for (code, label) in special_keycode_table() {
            if *code != 240 && parse_key_bitmap_has_code(&key_hex, *code) {
                supported_special_keys.push((*label).to_string());
            }
        }

        let sw_hex = read_sysfs_trimmed(dev_dir.join("capabilities/sw")).unwrap_or_default();
        let mut supported_switches = Vec::new();
        if let Ok(sw_bits) = u64::from_str_radix(sw_hex.trim(), 16) {
            if (sw_bits & (1 << 0)) != 0 {
                supported_switches.push("SW_LID".to_string());
            }
            if (sw_bits & (1 << 1)) != 0 {
                supported_switches.push("SW_TABLET_MODE".to_string());
            }
            if (sw_bits & (1 << 12)) != 0 {
                supported_switches.push("SW_ROTATE_LOCK".to_string());
            }
        }

        devices.push(InputDeviceInfo {
            event_node: node,
            path,
            name,
            phys,
            bustype,
            vendor,
            product,
            version,
            readable_by_user,
            supports_msc_scan,
            supported_special_keys,
            supported_switches,
        });
    }
    devices.sort_by(|a, b| a.event_node.cmp(&b.event_node));
    devices
}

pub fn inspect_input_drivers() -> Vec<InputDriverState> {
    let loaded_raw = fs::read_to_string("/proc/modules").unwrap_or_default();
    let loaded_set: Vec<&str> = loaded_raw
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();

    let acpi_entries: Vec<String> = fs::read_dir("/sys/bus/acpi/devices")
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();

    let candidates: &[(&str, &[&str])] = &[
        ("intel_hid", &["INT33D5", "INTC1051", "INTC1070", "INTC1076"]),
        ("intel_vbtn", &["INT33D6"]),
        ("hp_wmi", &["HPQ"]),
        ("thinkpad_acpi", &["LEN"]),
        ("asus_wmi", &["ATK"]),
        ("dell_wmi", &["DELL"]),
    ];

    let mut out = Vec::new();
    for (module_name, acpi_prefixes) in candidates {
        let loaded = loaded_set.contains(module_name);
        let acpi_devices_present: Vec<String> = acpi_entries
            .iter()
            .filter(|a| acpi_prefixes.iter().any(|p| a.starts_with(p)))
            .cloned()
            .collect();

        // Only include modules that are either loaded or have matching ACPI nodes (plus hp_wmi/intel_hid/intel_vbtn if WMI exists)
        let wmi_hp = *module_name == "hp_wmi"
            && Path::new("/sys/bus/wmi/devices/5FB7F034-2C63-45E9-BE91-3D44E2C707E4").exists();
        if !loaded && acpi_devices_present.is_empty() && !wmi_hp {
            continue;
        }

        let mut parameters = Vec::new();
        let param_dir = format!("/sys/module/{module_name}/parameters");
        if let Ok(entries) = fs::read_dir(&param_dir) {
            for e in entries.flatten() {
                let pname = e.file_name().to_string_lossy().to_string();
                if let Some(val) = read_sysfs_trimmed(e.path()) {
                    parameters.push((pname, val));
                }
            }
        }
        parameters.sort_by(|a, b| a.0.cmp(&b.0));

        out.push(InputDriverState {
            module_name: (*module_name).to_string(),
            loaded,
            acpi_devices_present,
            parameters,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_real_kernel_key_bitmap() {
        // From real Intel HID events on HP EliteBook x360 1030 G3:
        // key=81000300000000 5000004000 1e294000000020 0
        let bitmap = "81000300000000 5000004000 1e294000000020 0";
        // Word 0 (LSB) = 0, Word 1 (bits 64..127) = 0x1e294000000020
        // bit 113 (113 - 64 = 49): 1<<49 = 0x2000000000000 -> wait 0x1e294... bit 49 is set?
        // Let's test exact bit: KEY_VOLUMEUP = 115 -> 115-64 = 51 -> 1<<51 = 0x8000000000000
        // 0x1e294000000020 has bits: 52(0x10), 51(0x08), 50(0x04), 49(0x02) -> 0x1e = 11110 binary -> bits 52,51,50,49!
        assert!(parse_key_bitmap_has_code(bitmap, 113)); // KEY_MUTE (bit 49)
        assert!(parse_key_bitmap_has_code(bitmap, 114)); // KEY_VOLUMEDOWN (bit 50)
        assert!(parse_key_bitmap_has_code(bitmap, 115)); // KEY_VOLUMEUP (bit 51)
    }

    #[test]
    fn decodes_hp_wmi_bitmap() {
        // From real HP WMI hotkeys: key=180000 20000 0 4000000000 0 101000700000000 2302400 0 0
        let bitmap = "180000 20000 0 4000000000 0 101000700000000 2302400 0 0";
        // Word 3 (bits 192..255) = 0x101000700000000 -> bit 248 (248-192=56): 1<<56 = 0x0100000000000000!
        assert!(parse_key_bitmap_has_code(bitmap, 248)); // KEY_MICMUTE
        // Word 5 (bits 320..383) = 0x4000000000 -> 320+38 = 358
        // Word 7 (bits 448..511) = 0x20000 -> 448+17 = 465
        // Word 8 (bits 512..575) = 0x180000 -> 512+19=531 (KEY_TOUCHPAD_ON=0x213=531), 512+20=532 (KEY_TOUCHPAD_OFF=0x214=532)
        assert!(parse_key_bitmap_has_code(bitmap, 0x213));
        assert!(parse_key_bitmap_has_code(bitmap, 0x214));
    }
}
