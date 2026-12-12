use crate::pipewire_inspect::inspect_pipewire;
use kb_core::run_cmd_capture;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixerEndpoint {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub media_class: String,
    pub volume_pct: u8,
    pub muted: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixerStream {
    pub id: u64,
    pub app_name: String,
    pub media_name: String,
    pub direction: String, // "playback" | "capture"
    pub device_id: u64,
    pub volume_pct: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioMixerState {
    pub sinks: Vec<MixerEndpoint>,
    pub sources: Vec<MixerEndpoint>,
    pub streams: Vec<MixerStream>,
}

pub fn get_mixer_state() -> AudioMixerState {
    let pw = inspect_pipewire();
    let sinks = pw
        .sinks
        .into_iter()
        .map(|s| MixerEndpoint {
            id: s.id,
            name: s.name,
            description: s.description,
            media_class: s.media_class,
            volume_pct: (s.volume * 100.0).round() as u8,
            muted: s.muted,
            is_default: s.is_default,
        })
        .collect();

    let sources = pw
        .sources
        .into_iter()
        .map(|s| MixerEndpoint {
            id: s.id,
            name: s.name,
            description: s.description,
            media_class: s.media_class,
            volume_pct: (s.volume * 100.0).round() as u8,
            muted: s.muted,
            is_default: s.is_default,
        })
        .collect();

    let mut streams = Vec::new();
    if let Some(raw) = run_cmd_capture("pactl", &["-f", "json", "list", "sink-inputs"]) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&raw) {
            for item in arr {
                streams.push(parse_stream(&item, "playback", "sink"));
            }
        }
    }
    if let Some(raw) = run_cmd_capture("pactl", &["-f", "json", "list", "source-outputs"]) {
        if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&raw) {
            for item in arr {
                streams.push(parse_stream(&item, "capture", "source"));
            }
        }
    }

    AudioMixerState {
        sinks,
        sources,
        streams,
    }
}

fn parse_stream(v: &Value, direction: &str, dev_key: &str) -> MixerStream {
    let id = v.get("index").and_then(|x| x.as_u64()).unwrap_or(0);
    let app_name = v
        .pointer("/properties/application.name")
        .and_then(|x| x.as_str())
        .unwrap_or("Audio Application")
        .to_string();
    let media_name = v
        .pointer("/properties/media.name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let device_id = v.get(dev_key).and_then(|x| x.as_u64()).unwrap_or(0);
    let muted = v.get("mute").and_then(|x| x.as_bool()).unwrap_or(false);
    let volume_pct = v
        .pointer("/volume/front-left/value_percent")
        .and_then(|x| x.as_str())
        .and_then(|s| s.trim_end_matches('%').parse::<u8>().ok())
        .unwrap_or(100);

    MixerStream {
        id,
        app_name,
        media_name,
        direction: direction.to_string(),
        device_id,
        volume_pct,
        muted,
    }
}

pub fn set_node_volume(node_name: &str, media_class: &str, volume_pct: u8) -> anyhow::Result<()> {
    let sub = if media_class == "Audio/Source" {
        "set-source-volume"
    } else {
        "set-sink-volume"
    };
    let st = Command::new("pactl")
        .args([sub, node_name, &format!("{}%", volume_pct.min(150))])
        .status()?;
    if !st.success() {
        anyhow::bail!("pactl {sub} failed");
    }
    Ok(())
}

pub fn set_node_mute(node_name: &str, media_class: &str, muted: bool) -> anyhow::Result<()> {
    let sub = if media_class == "Audio/Source" {
        "set-source-mute"
    } else {
        "set-sink-mute"
    };
    let st = Command::new("pactl")
        .args([sub, node_name, if muted { "1" } else { "0" }])
        .status()?;
    if !st.success() {
        anyhow::bail!("pactl {sub} failed");
    }
    Ok(())
}

pub fn set_default_node(node_name: &str, media_class: &str) -> anyhow::Result<()> {
    let sub = if media_class == "Audio/Source" {
        "set-default-source"
    } else {
        "set-default-sink"
    };
    let st = Command::new("pactl").args([sub, node_name]).status()?;
    if !st.success() {
        anyhow::bail!("pactl {sub} failed");
    }
    Ok(())
}

pub fn set_stream_volume(stream_id: u64, direction: &str, volume_pct: u8) -> anyhow::Result<()> {
    let sub = if direction == "capture" {
        "set-source-output-volume"
    } else {
        "set-sink-input-volume"
    };
    let st = Command::new("pactl")
        .args([sub, &stream_id.to_string(), &format!("{}%", volume_pct.min(150))])
        .status()?;
    if !st.success() {
        anyhow::bail!("pactl {sub} failed");
    }
    Ok(())
}

pub fn set_stream_mute(stream_id: u64, direction: &str, muted: bool) -> anyhow::Result<()> {
    let sub = if direction == "capture" {
        "set-source-output-mute"
    } else {
        "set-sink-input-mute"
    };
    let st = Command::new("pactl")
        .args([sub, &stream_id.to_string(), if muted { "1" } else { "0" }])
        .status()?;
    if !st.success() {
        anyhow::bail!("pactl {sub} failed");
    }
    Ok(())
}
