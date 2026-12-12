use kb_core::run_cmd_capture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipeWirePort {
    pub name: String,
    pub description: String,
    pub direction: String, // "input" | "output"
    pub availability: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipeWireCard {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub active_profile: String,
    pub available_profiles: Vec<String>,
    pub ports: Vec<PipeWirePort>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipeWireNode {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub media_class: String,
    pub is_default: bool,
    pub muted: bool,
    pub volume: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipeWireSnapshot {
    pub pipewire_active: bool,
    pub pipewire_pulse_active: bool,
    pub wireplumber_active: bool,
    pub default_sink: Option<String>,
    pub default_source: Option<String>,
    pub configured_default_sink: Option<String>,
    pub configured_default_source: Option<String>,
    pub cards: Vec<PipeWireCard>,
    pub sinks: Vec<PipeWireNode>,
    pub sources: Vec<PipeWireNode>,
}

fn check_user_service_active(unit: &str) -> bool {
    std::process::Command::new("systemctl")
        .args(["--user", "is-active", "--quiet", unit])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn inspect_pipewire() -> PipeWireSnapshot {
    let pipewire_active = check_user_service_active("pipewire.service");
    let pipewire_pulse_active = check_user_service_active("pipewire-pulse.service");
    let wireplumber_active = check_user_service_active("wireplumber.service");

    let default_sink = run_cmd_capture("pactl", &["get-default-sink"]).map(|s| s.trim().to_string());
    let default_source =
        run_cmd_capture("pactl", &["get-default-source"]).map(|s| s.trim().to_string());

    let mut configured_default_sink = None;
    let mut configured_default_source = None;
    if let Some(wp_status) = run_cmd_capture("wpctl", &["status"]) {
        let mut in_settings = false;
        for line in wp_status.lines() {
            if line.trim_start().starts_with("Settings") {
                in_settings = true;
                continue;
            }
            if in_settings {
                if let Some(idx) = line.find("Audio/Sink") {
                    configured_default_sink = Some(line[idx + "Audio/Sink".len()..].trim().to_string());
                } else if let Some(idx) = line.find("Audio/Source") {
                    configured_default_source =
                        Some(line[idx + "Audio/Source".len()..].trim().to_string());
                }
            }
        }
    }

    let cards = parse_pactl_cards();
    let (sinks, sources) = parse_pw_nodes(default_sink.as_deref(), default_source.as_deref());

    PipeWireSnapshot {
        pipewire_active,
        pipewire_pulse_active,
        wireplumber_active,
        default_sink,
        default_source,
        configured_default_sink,
        configured_default_source,
        cards,
        sinks,
        sources,
    }
}

fn parse_pactl_cards() -> Vec<PipeWireCard> {
    let Some(json_str) = run_cmd_capture("pactl", &["-f", "json", "list", "cards"]) else {
        return Vec::new();
    };
    let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&json_str) else {
        return Vec::new();
    };

    let mut cards = Vec::new();
    for item in arr {
        let id = item.get("index").and_then(|v| v.as_u64()).unwrap_or(0);
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let description = item
            .pointer("/properties/device.description")
            .and_then(|v| v.as_str())
            .unwrap_or(&name)
            .to_string();
        let active_profile = item
            .get("active_profile")
            .and_then(|v| v.as_str())
            .unwrap_or("off")
            .to_string();

        let mut available_profiles = Vec::new();
        if let Some(Value::Object(profs)) = item.get("profiles") {
            for (pname, pval) in profs {
                let avail = pval.get("available").and_then(|v| v.as_bool()).unwrap_or(true);
                if avail {
                    available_profiles.push(pname.clone());
                }
            }
        }

        let mut ports = Vec::new();
        if let Some(Value::Object(port_map)) = item.get("ports") {
            for (pname, pval) in port_map {
                let desc = pval
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or(pname)
                    .to_string();
                let dir = pval
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let availability = pval
                    .get("availability")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                ports.push(PipeWirePort {
                    name: pname.clone(),
                    description: desc,
                    direction: dir,
                    availability,
                    active: false,
                });
            }
        }

        cards.push(PipeWireCard {
            id,
            name,
            description,
            active_profile,
            available_profiles,
            ports,
        });
    }
    cards
}

fn parse_pw_nodes(
    default_sink: Option<&str>,
    default_source: Option<&str>,
) -> (Vec<PipeWireNode>, Vec<PipeWireNode>) {
    let mut sinks = Vec::new();
    let mut sources = Vec::new();

    if let Some(raw) = run_cmd_capture("pactl", &["-f", "json", "list", "sinks"]) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&raw) {
            for s in arr {
                sinks.push(parse_pactl_node(&s, "Audio/Sink", default_sink));
            }
        }
    }
    if let Some(raw) = run_cmd_capture("pactl", &["-f", "json", "list", "sources"]) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&raw) {
            for s in arr {
                let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if name.ends_with(".monitor") {
                    continue;
                }
                sources.push(parse_pactl_node(&s, "Audio/Source", default_source));
            }
        }
    }
    (sinks, sources)
}

fn parse_pactl_node(v: &Value, media_class: &str, default_name: Option<&str>) -> PipeWireNode {
    let id = v.get("index").and_then(|x| x.as_u64()).unwrap_or(0);
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let description = v
        .get("description")
        .and_then(|x| x.as_str())
        .unwrap_or(&name)
        .to_string();
    let muted = v.get("mute").and_then(|x| x.as_bool()).unwrap_or(false);
    let volume = v
        .pointer("/volume/front-left/value_percent")
        .and_then(|x| x.as_str())
        .and_then(|s| s.trim_end_matches('%').parse::<f32>().ok())
        .map(|p| (p / 100.0).clamp(0.0, 1.5))
        .unwrap_or(1.0);

    PipeWireNode {
        id,
        is_default: default_name.map(|d| d == name).unwrap_or(false),
        name,
        description,
        media_class: media_class.to_string(),
        muted,
        volume,
    }
}
