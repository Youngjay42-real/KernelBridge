use alsa::mixer::{Mixer, Selem, SelemChannelId, SelemId};
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlsaCodecInfo {
    pub card_index: u32,
    pub codec_file: String,
    pub name: String,
    pub vendor_id: String,
    pub subsystem_id: String,
    pub revision_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlsaMixerControl {
    pub name: String,
    pub index: u32,
    pub playback_switch: Option<bool>,
    pub playback_volume_pct: Option<u8>,
    pub capture_switch: Option<bool>,
    pub capture_volume_pct: Option<u8>,
    pub enum_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlsaCardInfo {
    pub index: u32,
    pub id: String,
    pub longname: String,
    pub codecs: Vec<AlsaCodecInfo>,
    pub controls: Vec<AlsaMixerControl>,
    pub phantom_jacks: Vec<String>,
    pub capture_devices_present: bool,
    pub playback_devices_present: bool,
}

pub fn inspect_alsa_hardware() -> Vec<AlsaCardInfo> {
    let mut cards = Vec::new();
    let Ok(cards_txt) = fs::read_to_string("/proc/asound/cards") else {
        return cards;
    };

    let lines: Vec<&str> = cards_txt.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i].trim_start();
        if let Some((idx_part, rest)) = line.split_once('[') {
            if let Ok(card_idx) = idx_part.trim().parse::<u32>() {
                let id = rest
                    .split(']')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let longname = lines
                    .get(i + 1)
                    .map(|l| l.trim().to_string())
                    .unwrap_or_else(|| rest.to_string());

                let codecs = parse_codecs_for_card(card_idx);
                let controls = read_mixer_controls(card_idx);
                let phantom_jacks = read_phantom_jacks(card_idx);
                let (capture_devices_present, playback_devices_present) =
                    check_pcm_directions(card_idx);

                cards.push(AlsaCardInfo {
                    index: card_idx,
                    id,
                    longname,
                    codecs,
                    controls,
                    phantom_jacks,
                    capture_devices_present,
                    playback_devices_present,
                });
                i += 2;
                continue;
            }
        }
        i += 1;
    }

    cards
}

fn parse_codecs_for_card(card_idx: u32) -> Vec<AlsaCodecInfo> {
    let mut out = Vec::new();
    let card_dir = format!("/proc/asound/card{card_idx}");
    let Ok(entries) = fs::read_dir(&card_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let fname = entry.file_name().to_string_lossy().to_string();
        if !fname.starts_with("codec#") {
            continue;
        }
        let Ok(txt) = fs::read_to_string(entry.path()) else {
            continue;
        };
        let mut name = String::new();
        let mut vendor_id = String::new();
        let mut subsystem_id = String::new();
        let mut revision_id = String::new();
        for l in txt.lines().take(20) {
            if let Some(v) = l.strip_prefix("Codec:") {
                name = v.trim().to_string();
            } else if let Some(v) = l.strip_prefix("Vendor Id:") {
                vendor_id = v.trim().to_string();
            } else if let Some(v) = l.strip_prefix("Subsystem Id:") {
                subsystem_id = v.trim().to_string();
            } else if let Some(v) = l.strip_prefix("Revision Id:") {
                revision_id = v.trim().to_string();
            }
        }
        out.push(AlsaCodecInfo {
            card_index: card_idx,
            codec_file: fname,
            name,
            vendor_id,
            subsystem_id,
            revision_id,
        });
    }
    out
}

fn read_mixer_controls(card_idx: u32) -> Vec<AlsaMixerControl> {
    let mut controls = Vec::new();
    let hw_name = format!("hw:{card_idx}");
    let Ok(mixer) = Mixer::new(&hw_name, false) else {
        return controls;
    };

    for elem in mixer.iter() {
        let Some(selem) = Selem::new(elem) else {
            continue;
        };
        let sid: SelemId = selem.get_id();
        let name = sid.get_name().unwrap_or("unknown").to_string();
        let index = sid.get_index();

        let playback_switch = if selem.has_playback_switch() {
            selem
                .get_playback_switch(SelemChannelId::FrontLeft)
                .ok()
                .map(|v| v != 0)
        } else {
            None
        };

        let playback_volume_pct = if selem.has_playback_volume() {
            let (min, max) = selem.get_playback_volume_range();
            selem
                .get_playback_volume(SelemChannelId::FrontLeft)
                .ok()
                .map(|v| scale_pct(v, min, max))
        } else {
            None
        };

        let capture_switch = if selem.has_capture_switch() {
            selem
                .get_capture_switch(SelemChannelId::FrontLeft)
                .ok()
                .map(|v| v != 0)
        } else {
            None
        };

        let capture_volume_pct = if selem.has_capture_volume() {
            let (min, max) = selem.get_capture_volume_range();
            selem
                .get_capture_volume(SelemChannelId::FrontLeft)
                .ok()
                .map(|v| scale_pct(v, min, max))
        } else {
            None
        };

        let enum_value = if selem.is_enumerated() {
            selem
                .get_enum_item(SelemChannelId::FrontLeft)
                .ok()
                .and_then(|item| selem.get_enum_item_name(item).ok())
        } else {
            None
        };

        controls.push(AlsaMixerControl {
            name,
            index,
            playback_switch,
            playback_volume_pct,
            capture_switch,
            capture_volume_pct,
            enum_value,
        });
    }
    controls
}

fn scale_pct(val: i64, min: i64, max: i64) -> u8 {
    if max <= min {
        return 0;
    }
    let pct = ((val - min) as f64 / (max - min) as f64) * 100.0;
    pct.clamp(0.0, 100.0).round() as u8
}

fn read_phantom_jacks(card_idx: u32) -> Vec<String> {
    let mut phantoms = Vec::new();
    if let Some(out) = kb_core::run_cmd_capture("amixer", &["-c", &card_idx.to_string(), "controls"]) {
        for line in out.lines() {
            if line.contains("Phantom Jack") {
                if let Some(name_part) = line.split("name='").nth(1) {
                    phantoms.push(name_part.trim_end_matches('\'').to_string());
                }
            }
        }
    }
    phantoms
}

fn check_pcm_directions(card_idx: u32) -> (bool, bool) {
    let mut cap = false;
    let mut play = false;
    if let Ok(pcm_txt) = fs::read_to_string("/proc/asound/pcm") {
        let prefix = format!("{card_idx:02}-");
        for l in pcm_txt.lines() {
            if l.starts_with(&prefix) {
                if l.contains("capture") {
                    cap = true;
                }
                if l.contains("playback") {
                    play = true;
                }
            }
        }
    }
    (cap, play)
}

pub fn apply_alsa_control_setting(card_index: u32, control: &str, value: &str) -> anyhow::Result<String> {
    let card_arg = card_index.to_string();
    let out = std::process::Command::new("amixer")
        .args(["-c", &card_arg, "sset", control, value])
        .output()?;
    if !out.status.success() {
        anyhow::bail!(
            "amixer -c {} sset '{}' '{}' failed: {}",
            card_index,
            control,
            value,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(format!("Set ALSA control '{control}' on card {card_index} to '{value}'"))
}
