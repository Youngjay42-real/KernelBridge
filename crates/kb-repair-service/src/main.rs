use anyhow::Context;
use evdev::{Device, EventType, InputEventKind, MiscType};
use kb_core::{
    detect_machine_profile, map_package_name, PackageManager, PrivilegedCommand,
    PrivilegedResponse, RepairOperation,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Debug, Serialize, Deserialize)]
struct BackupEntry {
    target_path: String,
    existed: bool,
    backup_file: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CapturedEvdevEvent {
    device_path: String,
    device_name: String,
    phys: String,
    bustype: String,
    vendor: String,
    product: String,
    event_type: String,
    keycode_num: u16,
    keycode_name: String,
    scancode_hex: Option<String>,
    value: i32,
    diagnosis_hint: String,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) != Some("--stdin-json") {
        let resp = PrivilegedResponse {
            ok: false,
            message: "Usage: kernelbridge-repaird --stdin-json".to_string(),
            backup_manifest: Vec::new(),
            data: serde_json::Value::Null,
        };
        println!("{}", serde_json::to_string(&resp).unwrap());
        std::process::exit(1);
    }

    let mut input = String::new();
    if let Err(e) = io::stdin().read_to_string(&mut input) {
        emit_err(&format!("Failed to read stdin: {e}"));
    }

    let cmd: PrivilegedCommand = match serde_json::from_str(input.trim()) {
        Ok(c) => c,
        Err(e) => emit_err(&format!("Invalid command JSON: {e}")),
    };

    let res = match cmd {
        PrivilegedCommand::Ping => Ok(PrivilegedResponse {
            ok: true,
            message: "kernelbridge-repaird ready".to_string(),
            backup_manifest: Vec::new(),
            data: serde_json::Value::Null,
        }),
        PrivilegedCommand::ApplyOperations {
            transaction_id,
            backup_dir,
            operations,
        } => handle_apply(&transaction_id, &backup_dir, &operations),
        PrivilegedCommand::RollbackTransaction { backup_dir } => handle_rollback(&backup_dir),
        PrivilegedCommand::CaptureEvdevBurst { timeout_ms } => handle_evdev_burst(timeout_ms),
        PrivilegedCommand::RunUinputBridge { .. } => Ok(PrivilegedResponse {
            ok: false,
            message: "Use desktop user-session remap daemon or systemd service".to_string(),
            backup_manifest: Vec::new(),
            data: serde_json::Value::Null,
        }),
    };

    match res {
        Ok(r) => {
            println!("{}", serde_json::to_string(&r).unwrap());
        }
        Err(e) => emit_err(&format!("{e:#}")),
    }
}

fn emit_err(msg: &str) -> ! {
    let resp = PrivilegedResponse {
        ok: false,
        message: msg.to_string(),
        backup_manifest: Vec::new(),
        data: serde_json::Value::Null,
    };
    println!("{}", serde_json::to_string(&resp).unwrap());
    std::process::exit(0);
}

fn validate_safe_filename(name: &str, prefix: &str, ext: &str) -> anyhow::Result<()> {
    if name.contains('/') || name.contains("..") || !name.starts_with(prefix) || !name.ends_with(ext) {
        anyhow::bail!("Rejected unsafe filename `{name}`");
    }
    Ok(())
}

fn validate_allowlisted_module(module: &str) -> anyhow::Result<()> {
    let allowed = [
        "intel_hid",
        "intel_vbtn",
        "hp_wmi",
        "thinkpad_acpi",
        "asus_wmi",
        "dell_wmi",
        "snd_hda_intel",
        "btusb",
        "iwlwifi",
        "uvcvideo",
    ];
    if !allowed.contains(&module) {
        anyhow::bail!("Kernel module `{module}` is not in the repaird allowlist");
    }
    Ok(())
}

fn validate_allowlisted_sysfs(path: &str) -> anyhow::Result<()> {
    let p = Path::new(path);
    if path.contains("..") || !p.starts_with("/sys/") {
        anyhow::bail!("Invalid sysfs path `{path}`");
    }
    let ok = (path.starts_with("/sys/class/drm/") && path.ends_with("/privacy_screen_sw_state"))
        || (path.starts_with("/sys/class/leds/") && path.ends_with("/brightness"))
        || path == "/sys/power/mem_sleep";
    if !ok {
        anyhow::bail!("Sysfs path `{path}` is not allowlisted for write");
    }
    Ok(())
}

fn backup_target(backup_dir: &Path, target: &Path, entries: &mut Vec<BackupEntry>) -> anyhow::Result<()> {
    fs::create_dir_all(backup_dir)?;
    let existed = target.exists();
    let backup_file = if existed {
        let fname = format!(
            "{}.bak",
            target
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".to_string())
        );
        let dest = backup_dir.join(&fname);
        fs::copy(target, &dest)?;
        Some(dest.display().to_string())
    } else {
        None
    };
    entries.push(BackupEntry {
        target_path: target.display().to_string(),
        existed,
        backup_file,
    });
    Ok(())
}

fn handle_apply(
    transaction_id: &str,
    backup_dir: &str,
    operations: &[RepairOperation],
) -> anyhow::Result<PrivilegedResponse> {
    let bdir = PathBuf::from(backup_dir);
    let mut backups = Vec::new();
    let mut notes = Vec::new();

    for op in operations {
        match op {
            RepairOperation::WriteModprobeConf {
                filename,
                content,
                reload_module,
            } => {
                validate_safe_filename(filename, "90-kernelbridge-", ".conf")?;
                let target = PathBuf::from("/etc/modprobe.d").join(filename);
                backup_target(&bdir, &target, &mut backups)?;
                fs::write(&target, content)
                    .with_context(|| format!("Writing {}", target.display()))?;
                notes.push(format!("Wrote {}", target.display()));
                if let Some(mod_name) = reload_module {
                    validate_allowlisted_module(mod_name)?;
                    let _ = Command::new("modprobe").args(["-r", mod_name]).output();
                    let out = Command::new("modprobe").arg(mod_name).output()?;
                    if !out.status.success() {
                        anyhow::bail!(
                            "modprobe {} failed: {}",
                            mod_name,
                            String::from_utf8_lossy(&out.stderr)
                        );
                    }
                    notes.push(format!("Reloaded module `{mod_name}`"));
                }
            }
            RepairOperation::WriteHwdbRule { filename, content } => {
                validate_safe_filename(filename, "90-kernelbridge-", ".hwdb")?;
                let target = PathBuf::from("/etc/udev/hwdb.d").join(filename);
                fs::create_dir_all("/etc/udev/hwdb.d")?;
                backup_target(&bdir, &target, &mut backups)?;
                fs::write(&target, content)?;
                let st = Command::new("systemd-hwdb").arg("update").status()?;
                if !st.success() {
                    anyhow::bail!("systemd-hwdb update failed");
                }
                let _ = Command::new("udevadm")
                    .args(["trigger", "--subsystem-match=input"])
                    .status();
                notes.push(format!("Installed and compiled {}", target.display()));
            }
            RepairOperation::WriteFirmwarePatch { filename, content } => {
                validate_safe_filename(filename, "kernelbridge-", ".fw")?;
                let target = PathBuf::from("/lib/firmware").join(filename);
                backup_target(&bdir, &target, &mut backups)?;
                fs::write(&target, content)?;
                notes.push(format!("Wrote firmware patch {}", target.display()));
            }
            RepairOperation::ReloadKernelModule { module, options } => {
                validate_allowlisted_module(module)?;
                let _ = Command::new("modprobe").args(["-r", module]).output();
                let mut cmd = Command::new("modprobe");
                cmd.arg(module);
                for opt in options {
                    cmd.arg(opt);
                }
                let out = cmd.output()?;
                if !out.status.success() {
                    anyhow::bail!(
                        "modprobe {} failed: {}",
                        module,
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
                notes.push(format!("Loaded kernel module `{module}`"));
            }
            RepairOperation::RestartSystemService { unit } => {
                let allowed_units = [
                    "NetworkManager.service",
                    "bluetooth.service",
                    "fprintd.service",
                    "iio-sensor-proxy.service",
                    "nvidia-persistenced.service",
                ];
                if !allowed_units.contains(&unit.as_str()) {
                    anyhow::bail!("Service `{unit}` is not allowlisted");
                }
                let out = Command::new("systemctl").args(["restart", unit]).output()?;
                if !out.status.success() {
                    anyhow::bail!(
                        "systemctl restart {} failed: {}",
                        unit,
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
                notes.push(format!("Restarted `{unit}`"));
            }
            RepairOperation::SetSysfsValue { path, value } => {
                validate_allowlisted_sysfs(path)?;
                fs::write(path, value)?;
                notes.push(format!("Set {path} = {value}"));
            }
            RepairOperation::RfkillUnblock { target } => {
                let allowed = ["wifi", "wlan", "bluetooth", "all"];
                if !allowed.contains(&target.as_str()) {
                    anyhow::bail!("Unsafe rfkill target `{target}`");
                }
                let st = Command::new("rfkill").args(["unblock", target]).status()?;
                if !st.success() {
                    anyhow::bail!("rfkill unblock {target} failed");
                }
                notes.push(format!("Unblocked rfkill target `{target}`"));
            }
            RepairOperation::InstallPackages { logical_package } => {
                let profile = detect_machine_profile();
                let pkgs = map_package_name(&profile.package_manager, logical_package)
                    .ok_or_else(|| anyhow::anyhow!("Unknown logical package `{logical_package}` for {:?}", profile.package_manager))?;
                let mut cmd = match profile.package_manager {
                    PackageManager::Apt => {
                        let mut c = Command::new("apt-get");
                        c.args(["install", "-y"]).args(&pkgs);
                        c
                    }
                    PackageManager::Dnf => {
                        let dnf_bin = if Path::new("/usr/bin/dnf5").exists() {
                            "dnf5"
                        } else {
                            "dnf"
                        };
                        let mut c = Command::new(dnf_bin);
                        c.args(["install", "-y"]).args(&pkgs);
                        c
                    }
                    PackageManager::Pacman => {
                        let mut c = Command::new("pacman");
                        c.args(["-S", "--noconfirm", "--needed"]).args(&pkgs);
                        c
                    }
                    PackageManager::Zypper => {
                        let mut c = Command::new("zypper");
                        c.args(["install", "-y"]).args(&pkgs);
                        c
                    }
                    PackageManager::Unknown => anyhow::bail!("Unsupported package manager"),
                };
                let out = cmd.output()?;
                if !out.status.success() {
                    anyhow::bail!(
                        "Package install failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
                notes.push(format!("Installed verified packages: {}", pkgs.join(", ")));
            }
            other => {
                anyhow::bail!("Operation {:?} should run in user session, not repaird", other);
            }
        }
    }

    if !backups.is_empty() {
        fs::create_dir_all(&bdir)?;
        fs::write(
            bdir.join("manifest.json"),
            serde_json::to_string_pretty(&backups)?,
        )?;
    }

    Ok(PrivilegedResponse {
        ok: true,
        message: format!("Transaction {transaction_id}: {}", notes.join("; ")),
        backup_manifest: backups.into_iter().map(|b| b.target_path).collect(),
        data: serde_json::Value::Null,
    })
}

fn handle_rollback(backup_dir: &str) -> anyhow::Result<PrivilegedResponse> {
    let manifest_path = PathBuf::from(backup_dir).join("manifest.json");
    if !manifest_path.exists() {
        return Ok(PrivilegedResponse {
            ok: true,
            message: "No privileged file backups required restoration.".to_string(),
            backup_manifest: Vec::new(),
            data: serde_json::Value::Null,
        });
    }
    let raw = fs::read_to_string(&manifest_path)?;
    let entries: Vec<BackupEntry> = serde_json::from_str(&raw)?;
    let mut restored = Vec::new();
    let mut need_hwdb_update = false;

    for entry in entries.into_iter().rev() {
        let target = PathBuf::from(&entry.target_path);
        if entry.existed {
            if let Some(bak) = entry.backup_file {
                fs::copy(&bak, &target)?;
                restored.push(format!("Restored {}", target.display()));
            }
        } else if target.exists() {
            fs::remove_file(&target)?;
            restored.push(format!("Removed {}", target.display()));
        }
        if entry.target_path.contains("/udev/hwdb.d/") {
            need_hwdb_update = true;
        }
    }

    if need_hwdb_update {
        let _ = Command::new("systemd-hwdb").arg("update").status();
        let _ = Command::new("udevadm")
            .args(["trigger", "--subsystem-match=input"])
            .status();
    }

    Ok(PrivilegedResponse {
        ok: true,
        message: restored.join("; "),
        backup_manifest: restored,
        data: serde_json::Value::Null,
    })
}

fn handle_evdev_burst(timeout_ms: u64) -> anyhow::Result<PrivilegedResponse> {
    let mut open_devs: Vec<(String, Device)> = Vec::new();
    if let Ok(entries) = fs::read_dir("/dev/input") {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if !fname.starts_with("event") {
                continue;
            }
            let path = entry.path();
            if let Ok(dev) = Device::open(&path) {
                let fd = dev.as_raw_fd();
                unsafe {
                    let flags = nix::libc::fcntl(fd, nix::libc::F_GETFL);
                    if flags >= 0 {
                        nix::libc::fcntl(fd, nix::libc::F_SETFL, flags | 0o4000);
                    }
                }
                open_devs.push((path.display().to_string(), dev));
            }
        }
    }

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(1000, 15_000));
    let mut events = Vec::new();
    let mut last_scan: Option<String> = None;

    while Instant::now() < deadline {
        for (path, dev) in &mut open_devs {
            let dev_name = dev.name().unwrap_or("unknown").to_string();
            let phys = dev.physical_path().unwrap_or("").to_string();
            let id = dev.input_id();
            if let Ok(iter) = dev.fetch_events() {
                for ev in iter {
                    match ev.kind() {
                        InputEventKind::Misc(MiscType::MSC_SCAN) => {
                            last_scan = Some(format!("0x{:x}", ev.value() as u32));
                        }
                        InputEventKind::Key(key) if ev.value() == 1 => {
                            let code = key.code();
                            let kname = format!("{key:?}");
                            let hint = if code == 240 {
                                "Unmapped scancode (KEY_UNKNOWN) — fixable via udev hwdb"
                            } else {
                                "Kernel event received — check desktop shortcut or remap action"
                            };
                            events.push(CapturedEvdevEvent {
                                device_path: path.clone(),
                                device_name: dev_name.clone(),
                                phys: phys.clone(),
                                bustype: format!("{:?}", id.bus_type()),
                                vendor: format!("{:04x}", id.vendor()),
                                product: format!("{:04x}", id.product()),
                                event_type: "EV_KEY".to_string(),
                                keycode_num: code,
                                keycode_name: kname,
                                scancode_hex: last_scan.take(),
                                value: ev.value(),
                                diagnosis_hint: hint.to_string(),
                            });
                        }
                        InputEventKind::Switch(sw) => {
                            events.push(CapturedEvdevEvent {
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
                                diagnosis_hint: "Convertible switch event".to_string(),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        if !events.is_empty() {
            std::thread::sleep(Duration::from_millis(80));
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    Ok(PrivilegedResponse {
        ok: true,
        message: format!("Captured {} event(s)", events.len()),
        backup_manifest: Vec::new(),
        data: serde_json::to_value(events)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_strict_allowlists() {
        assert!(validate_safe_filename("90-kernelbridge-keys.hwdb", "90-kernelbridge-", ".hwdb").is_ok());
        assert!(validate_safe_filename("../evil.hwdb", "90-kernelbridge-", ".hwdb").is_err());
        assert!(validate_safe_filename("other.hwdb", "90-kernelbridge-", ".hwdb").is_err());

        assert!(validate_allowlisted_module("intel_hid").is_ok());
        assert!(validate_allowlisted_module("arbitrary_evil_mod").is_err());

        assert!(validate_allowlisted_sysfs("/sys/class/drm/card1-eDP-1/privacy_screen_sw_state").is_ok());
        assert!(validate_allowlisted_sysfs("/etc/shadow").is_err());
        assert!(validate_allowlisted_sysfs("/sys/../etc/passwd").is_err());
    }
}
