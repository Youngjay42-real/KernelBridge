use kb_core::{run_cmd_capture, DesktopEnvironment};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopBindingStatus {
    pub desktop: String,
    pub key_name: String,
    pub configured: bool,
    pub config_source: String,
    pub current_binding: Option<String>,
}

pub fn inspect_desktop_bindings(de: &DesktopEnvironment) -> Vec<DesktopBindingStatus> {
    let mut results = Vec::new();
    let watched_keys = [
        "XF86AudioRaiseVolume",
        "XF86AudioLowerVolume",
        "XF86AudioMute",
        "XF86AudioMicMute",
        "XF86Display",
        "XF86Calendar",
        "XF86Phone",
        "XF86HangUp",
        "XF86Tools",
        "KEY_PRIVACY_SCREEN_TOGGLE",
    ];

    match de {
        DesktopEnvironment::Hyprland => {
            let binds_raw = run_cmd_capture("hyprctl", &["binds"]).unwrap_or_default();
            let kb_conf = dirs::config_dir()
                .map(|d| d.join("hypr/conf.d/kernelbridge-keys.conf"))
                .and_then(|p| fs::read_to_string(p).ok())
                .unwrap_or_default();
            let combined = format!("{binds_raw}\n{kb_conf}");
            for k in watched_keys {
                let found = combined.contains(k);
                results.push(DesktopBindingStatus {
                    desktop: "Hyprland".to_string(),
                    key_name: k.to_string(),
                    configured: found,
                    config_source: "hyprctl binds / conf.d".to_string(),
                    current_binding: if found { Some("bound".to_string()) } else { None },
                });
            }
        }
        DesktopEnvironment::Gnome => {
            let custom = run_cmd_capture(
                "gsettings",
                &[
                    "get",
                    "org.gnome.settings-daemon.plugins.media-keys",
                    "custom-keybindings",
                ],
            )
            .unwrap_or_default();
            for k in watched_keys {
                let builtin = matches!(
                    k,
                    "XF86AudioRaiseVolume"
                        | "XF86AudioLowerVolume"
                        | "XF86AudioMute"
                        | "XF86AudioMicMute"
                        | "XF86Display"
                );
                let found_custom = custom.to_lowercase().contains(&k.to_lowercase());
                results.push(DesktopBindingStatus {
                    desktop: "GNOME".to_string(),
                    key_name: k.to_string(),
                    configured: builtin || found_custom,
                    config_source: if builtin {
                        "gnome-settings-daemon built-in".to_string()
                    } else {
                        "gsettings custom-keybindings".to_string()
                    },
                    current_binding: if builtin {
                        Some("system default".to_string())
                    } else if found_custom {
                        Some("custom".to_string())
                    } else {
                        None
                    },
                });
            }
        }
        DesktopEnvironment::Sway => {
            let sway_cfg = dirs::config_dir()
                .map(|d| d.join("sway/config"))
                .and_then(|p| fs::read_to_string(p).ok())
                .unwrap_or_default();
            for k in watched_keys {
                let found = sway_cfg.contains(k);
                results.push(DesktopBindingStatus {
                    desktop: "Sway".to_string(),
                    key_name: k.to_string(),
                    configured: found,
                    config_source: "~/.config/sway/config".to_string(),
                    current_binding: if found { Some("bound".to_string()) } else { None },
                });
            }
        }
        _ => {
            for k in watched_keys {
                results.push(DesktopBindingStatus {
                    desktop: format!("{de:?}"),
                    key_name: k.to_string(),
                    configured: false,
                    config_source: "user desktop config".to_string(),
                    current_binding: None,
                });
            }
        }
    }

    results
}

/// Applies a user-level persistent keybinding in the active desktop environment.
pub fn apply_desktop_shortcut(
    de: &DesktopEnvironment,
    key_name: &str,
    action_command: &str,
    description: &str,
) -> anyhow::Result<String> {
    match de {
        DesktopEnvironment::Hyprland => {
            let conf_dir = dirs::config_dir()
                .ok_or_else(|| anyhow::anyhow!("No XDG_CONFIG_DIR"))?
                .join("hypr/conf.d");
            fs::create_dir_all(&conf_dir)?;
            let kb_file = conf_dir.join("kernelbridge-keys.conf");
            let existing = fs::read_to_string(&kb_file).unwrap_or_default();
            let line = format!("bindl = , {key_name}, exec, {action_command} # {description}");
            let mut lines: Vec<String> = existing
                .lines()
                .filter(|l| !l.contains(&format!(", {key_name},")))
                .map(|s| s.to_string())
                .collect();
            lines.push(line.clone());
            fs::write(&kb_file, format!("{}\n", lines.join("\n")))?;

            // Ensure hyprland.conf sources conf.d/kernelbridge-keys.conf
            if let Some(main_conf) = dirs::config_dir().map(|d| d.join("hypr/hyprland.conf")) {
                if main_conf.exists() {
                    let main_txt = fs::read_to_string(&main_conf).unwrap_or_default();
                    let source_line = "source = ~/.config/hypr/conf.d/kernelbridge-keys.conf";
                    if !main_txt.contains("kernelbridge-keys.conf") {
                        fs::write(&main_conf, format!("{main_txt}\n{source_line}\n"))?;
                    }
                }
            }

            let _ = std::process::Command::new("hyprctl")
                .args(["keyword", "bindl", &format!(", {key_name}, exec, {action_command}")])
                .output();
            Ok(format!("Configured Hyprland binding in {}", kb_file.display()))
        }
        DesktopEnvironment::Sway => {
            let conf_dir = dirs::config_dir()
                .ok_or_else(|| anyhow::anyhow!("No XDG_CONFIG_DIR"))?
                .join("sway/config.d");
            fs::create_dir_all(&conf_dir)?;
            let kb_file = conf_dir.join("90-kernelbridge-keys.conf");
            let existing = fs::read_to_string(&kb_file).unwrap_or_default();
            let line = format!("bindsym --locked {key_name} exec {action_command} # {description}");
            let mut lines: Vec<String> = existing
                .lines()
                .filter(|l| !l.contains(&format!(" {key_name} ")))
                .map(|s| s.to_string())
                .collect();
            lines.push(line);
            fs::write(&kb_file, format!("{}\n", lines.join("\n")))?;
            let _ = std::process::Command::new("swaymsg").arg("reload").output();
            Ok(format!("Configured Sway binding in {}", kb_file.display()))
        }
        DesktopEnvironment::Gnome => {
            let slug: String = key_name
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_lowercase();
            let path = format!(
                "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/kb-{slug}/"
            );
            let existing = run_cmd_capture(
                "gsettings",
                &[
                    "get",
                    "org.gnome.settings-daemon.plugins.media-keys",
                    "custom-keybindings",
                ],
            )
            .unwrap_or_else(|| "[]".to_string());
            let mut paths: Vec<String> = if existing.trim() == "@as []" || existing.trim() == "[]" {
                Vec::new()
            } else {
                existing
                    .trim()
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .split(',')
                    .map(|s| s.trim().trim_matches('\'').to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            };
            if !paths.contains(&path) {
                paths.push(path.clone());
            }
            let list_literal = format!(
                "[{}]",
                paths
                    .iter()
                    .map(|p| format!("'{p}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );

            let schema_path = format!(
                "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding:{path}"
            );
            for args in [
                vec!["set", &schema_path, "name", description],
                vec!["set", &schema_path, "command", action_command],
                vec!["set", &schema_path, "binding", key_name],
                vec![
                    "set",
                    "org.gnome.settings-daemon.plugins.media-keys",
                    "custom-keybindings",
                    &list_literal,
                ],
            ] {
                let st = std::process::Command::new("gsettings").args(&args).status()?;
                if !st.success() {
                    anyhow::bail!("gsettings failed for {:?}", args);
                }
            }
            Ok(format!("Configured GNOME custom keybinding at {path}"))
        }
        _ => {
            // Write XDG autostart / xbindkeys fallback config cleanly
            let kb_dir: PathBuf = dirs::config_dir()
                .ok_or_else(|| anyhow::anyhow!("No XDG_CONFIG_DIR"))?
                .join("kernelbridge");
            fs::create_dir_all(&kb_dir)?;
            let rc = kb_dir.join("xbindkeysrc");
            let existing = fs::read_to_string(&rc).unwrap_or_default();
            let entry = format!("\"{action_command}\"\n  {key_name}\n");
            if !existing.contains(key_name) {
                fs::write(&rc, format!("{existing}\n{entry}"))?;
            }
            Ok(format!(
                "Saved desktop shortcut definition to {} (pair with KernelBridge uinput remap service for Wayland/X11)",
                rc.display()
            ))
        }
    }
}
