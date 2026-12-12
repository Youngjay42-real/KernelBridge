use kb_audio::{diagnose_audio_category, get_mixer_state, inspect_alsa_hardware};
use kb_core::{detect_machine_profile, HardwareCategory};

#[test]
fn live_host_audio_diagnosis_and_mixer_work() {
    let profile = detect_machine_profile();
    let alsa_cards = inspect_alsa_hardware();
    println!("ALSA cards found: {}", alsa_cards.len());
    for c in &alsa_cards {
        println!("  Card {}: {} | codecs={:?} | phantom_jacks={:?}", c.index, c.id, c.codecs.len(), c.phantom_jacks);
    }

    let mic_diag = diagnose_audio_category(&profile, HardwareCategory::Microphone);
    assert!(!mic_diag.steps.is_empty());
    println!("Mic diagnosis: {} | strategies={}", mic_diag.problem_summary, mic_diag.strategies.len());
    for s in &mic_diag.strategies {
        println!("  -> Strategy [{}]: {}", s.id, s.title);
    }

    let mixer = get_mixer_state();
    println!("Mixer sinks={}, sources={}, streams={}", mixer.sinks.len(), mixer.sources.len(), mixer.streams.len());
}
