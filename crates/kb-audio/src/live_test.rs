use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MicTestResult {
    pub captured_samples: usize,
    pub sample_rate_hz: u32,
    pub peak_level: f32, // 0.0..=1.0
    pub rms_dbfs: f32,
    pub signal_detected: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerTestResult {
    pub played: bool,
    pub channel: String,
    pub summary: String,
}

/// Captures ~1.2 seconds of real PCM audio from the active PipeWire source (or ALSA default)
/// and measures real peak + RMS dBFS so a silent/broken microphone is never falsely marked working.
pub fn sample_microphone_live(duration_ms: u64) -> anyhow::Result<MicTestResult> {
    let secs = (duration_ms.clamp(400, 5000) as f32) / 1000.0;
    let tmp_wav = std::env::temp_dir().join(format!("kb-mic-test-{}.wav", std::process::id()));
    let _ = fs::remove_file(&tmp_wav);

    let sample_rate = 16_000u32;
    let status = Command::new("arecord")
        .args([
            "-f",
            "S16_LE",
            "-r",
            "16000",
            "-c",
            "1",
            "-d",
            &format!("{}", secs.ceil() as u32),
            tmp_wav.to_str().unwrap_or("/tmp/kb-mic-test.wav"),
        ])
        .output()?;

    if !status.status.success() || !tmp_wav.exists() {
        anyhow::bail!(
            "Failed to capture audio via arecord/PipeWire: {}",
            String::from_utf8_lossy(&status.stderr).trim()
        );
    }

    let bytes = fs::read(&tmp_wav)?;
    let _ = fs::remove_file(&tmp_wav);

    if bytes.len() <= 44 {
        return Ok(MicTestResult {
            captured_samples: 0,
            sample_rate_hz: sample_rate,
            peak_level: 0.0,
            rms_dbfs: -96.0,
            signal_detected: false,
            summary: "Capture produced zero audio frames.".to_string(),
        });
    }

    let pcm_bytes = &bytes[44..];
    let mut sum_sq = 0.0f64;
    let mut peak = 0i32;
    let mut count = 0usize;

    for chunk in pcm_bytes.chunks_exact(2) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
        let abs = sample.abs();
        if abs > peak {
            peak = abs;
        }
        let norm = (sample as f64) / 32768.0;
        sum_sq += norm * norm;
        count += 1;
    }

    let peak_level = (peak as f32) / 32768.0;
    let rms = if count > 0 {
        (sum_sq / count as f64).sqrt()
    } else {
        0.0
    };
    let rms_dbfs = if rms > 1e-6 {
        (20.0 * rms.log10()) as f32
    } else {
        -96.0
    };
    // Real ambient room / speech threshold above digital zero / pure electrical noise
    let signal_detected = peak_level > 0.004 && rms_dbfs > -62.0;

    let summary = if signal_detected {
        format!(
            "Real audio signal captured: peak {:.1}%, RMS {:.1} dBFS across {} samples.",
            peak_level * 100.0,
            rms_dbfs,
            count
        )
    } else {
        format!(
            "Microphone stream opened ({count} samples), but audio remained near digital silence (peak {:.2}%, RMS {:.1} dBFS). Try speaking closer or applying another repair strategy.",
            peak_level * 100.0,
            rms_dbfs
        )
    };

    Ok(MicTestResult {
        captured_samples: count,
        sample_rate_hz: sample_rate,
        peak_level,
        rms_dbfs,
        signal_detected,
        summary,
    })
}

/// Synthesizes a clean stereo PCM WAV chime and plays it via PipeWire/ALSA.
/// `channel`: "left" | "right" | "both"
pub fn play_speaker_test_tone(channel: &str) -> anyhow::Result<SpeakerTestResult> {
    let sample_rate = 44_100u32;
    let duration_samples = (sample_rate as f32 * 0.75) as usize;
    let mut pcm_data: Vec<u8> = Vec::with_capacity(44 + duration_samples * 4);

    let data_bytes = (duration_samples * 4) as u32;
    let file_size = 36 + data_bytes;
    pcm_data.extend_from_slice(b"RIFF");
    pcm_data.extend_from_slice(&file_size.to_le_bytes());
    pcm_data.extend_from_slice(b"WAVEfmt ");
    pcm_data.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk
    pcm_data.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    pcm_data.extend_from_slice(&2u16.to_le_bytes()); // stereo
    pcm_data.extend_from_slice(&sample_rate.to_le_bytes());
    pcm_data.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    pcm_data.extend_from_slice(&4u16.to_le_bytes());
    pcm_data.extend_from_slice(&16u16.to_le_bytes());
    pcm_data.extend_from_slice(b"data");
    pcm_data.extend_from_slice(&data_bytes.to_le_bytes());

    let (l_gain, r_gain) = match channel {
        "left" => (1.0f32, 0.0f32),
        "right" => (0.0f32, 1.0f32),
        _ => (1.0f32, 1.0f32),
    };

    for i in 0..duration_samples {
        let t = i as f32 / sample_rate as f32;
        let env = (t / 0.05).min(1.0) * ((0.75 - t) / 0.15).clamp(0.0, 1.0);
        let freq = if t < 0.35 { 523.25 } else { 659.25 };
        let val = (2.0 * std::f32::consts::PI * freq * t).sin() * env * 0.32;
        let l = (val * l_gain * 32767.0) as i16;
        let r = (val * r_gain * 32767.0) as i16;
        pcm_data.extend_from_slice(&l.to_le_bytes());
        pcm_data.extend_from_slice(&r.to_le_bytes());
    }

    let tmp_wav = std::env::temp_dir().join(format!("kb-spk-test-{}.wav", std::process::id()));
    fs::write(&tmp_wav, pcm_data)?;

    let out = Command::new("pw-play")
        .arg(&tmp_wav)
        .output()
        .or_else(|_| Command::new("aplay").arg(&tmp_wav).output())?;
    let _ = fs::remove_file(&tmp_wav);

    if !out.status.success() {
        anyhow::bail!(
            "Audio playback failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }

    Ok(SpeakerTestResult {
        played: true,
        channel: channel.to_string(),
        summary: format!("Played diagnostic chime on `{channel}` channel."),
    })
}
