use crate::alsa_inspect::inspect_alsa_hardware;
use crate::pipewire_inspect::inspect_pipewire;
use kb_core::{
    DiagnosisReport, DiagnosticStep, HardwareCategory, MachineProfile, RepairOperation,
    RepairRiskLevel, RepairStrategy, VerificationOutcome,
};

pub fn diagnose_audio_category(
    _profile: &MachineProfile,
    category: HardwareCategory,
) -> DiagnosisReport {
    let alsa_cards = inspect_alsa_hardware();
    let pw = inspect_pipewire();

    let mut steps = Vec::new();
    let mut strategies = Vec::new();

    // Step 1: PipeWire & WirePlumber services
    let services_ok = pw.pipewire_active && pw.pipewire_pulse_active && pw.wireplumber_active;
    steps.push(DiagnosticStep {
        layer: "Audio Services (PipeWire / WirePlumber)".to_string(),
        status: if services_ok { "ok" } else { "failed" }.to_string(),
        summary: if services_ok {
            "pipewire, pipewire-pulse, and wireplumber user services are active".to_string()
        } else {
            format!(
                "Audio session service failure (pipewire={}, pipewire-pulse={}, wireplumber={})",
                pw.pipewire_active, pw.pipewire_pulse_active, pw.wireplumber_active
            )
        },
        evidence: "Inspected via `systemctl --user is-active`".to_string(),
    });

    if !services_ok {
        strategies.push(RepairStrategy {
            id: "restart_pipewire_stack".to_string(),
            title: "Restart PipeWire, pipewire-pulse, and WirePlumber services".to_string(),
            explanation: "Restarts the user audio graph daemon and session policy manager cleanly without requiring root privileges.".to_string(),
            risk: RepairRiskLevel::Low,
            requires_privilege: false,
            requires_reboot_for_full_effect: false,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::RestartUserService {
                units: vec![
                    "pipewire.service".to_string(),
                    "pipewire-pulse.service".to_string(),
                    "wireplumber.service".to_string(),
                ],
            }],
            verification_hint: "Verifies all 3 PipeWire services are active and endpoints enumerate.".to_string(),
        });
    }

    // Step 2: ALSA card & codec inspection
    let primary_card = alsa_cards.first();
    let has_conexant_cx11970 = primary_card
        .map(|c| {
            c.codecs
                .iter()
                .any(|co| co.vendor_id.eq_ignore_ascii_case("0x14f120d0") || co.name.contains("CX11970"))
        })
        .unwrap_or(false);

    if let Some(card) = primary_card {
        let codec_summary = card
            .codecs
            .iter()
            .map(|c| format!("{} ({} sub {})", c.name, c.vendor_id, c.subsystem_id))
            .collect::<Vec<_>>()
            .join("; ");
        steps.push(DiagnosticStep {
            layer: "ALSA Hardware & Codec".to_string(),
            status: if card.capture_devices_present || card.playback_devices_present {
                "ok".to_string()
            } else {
                "failed".to_string()
            },
            summary: format!("Card {} [{}]: {}", card.index, card.id, codec_summary),
            evidence: format!(
                "Playback PCM={}, Capture PCM={}, Phantom jacks={}",
                card.playback_devices_present,
                card.capture_devices_present,
                if card.phantom_jacks.is_empty() {
                    "none".to_string()
                } else {
                    card.phantom_jacks.join(", ")
                }
            ),
        });
    } else {
        steps.push(DiagnosticStep {
            layer: "ALSA Hardware & Codec".to_string(),
            status: "failed".to_string(),
            summary: "No ALSA sound cards detected in /proc/asound/cards".to_string(),
            evidence: "Missing HDA/SOF firmware or snd_hda_intel / snd_sof driver failure".to_string(),
        });

        strategies.push(RepairStrategy {
            id: "install_sof_firmware_and_reload".to_string(),
            title: "Install SOF / ALSA audio firmware and reload Intel audio driver".to_string(),
            explanation: "Installs distribution SOF audio firmware packages and reloads snd_hda_intel.".to_string(),
            risk: RepairRiskLevel::Medium,
            requires_privilege: true,
            requires_reboot_for_full_effect: true,
            source: "built_in".to_string(),
            operations: vec![RepairOperation::InstallPackages {
                logical_package: "sof-firmware".to_string(),
            }],
            verification_hint: "Checks /proc/asound/cards after driver reload.".to_string(),
        });
    }

    // Step 3: Profile & routing checks
    if let Some(pw_card) = pw.cards.first() {
        let is_off = pw_card.active_profile == "off";
        let has_duplex = pw_card
            .available_profiles
            .iter()
            .any(|p| p.contains("output:") && p.contains("input:"));
        let profile_missing_input =
            matches!(category, HardwareCategory::Microphone) && !pw_card.active_profile.contains("input:");

        steps.push(DiagnosticStep {
            layer: "PipeWire Card Profile & Routing".to_string(),
            status: if is_off || profile_missing_input {
                "failed"
            } else {
                "ok"
            }
            .to_string(),
            summary: format!(
                "Card `{}` active profile: `{}`",
                pw_card.description, pw_card.active_profile
            ),
            evidence: format!("Available profiles: {}", pw_card.available_profiles.join(", ")),
        });

        if (is_off || profile_missing_input) && has_duplex {
            if let Some(duplex) = pw_card
                .available_profiles
                .iter()
                .find(|p| p.contains("output:analog-stereo+input:analog-stereo"))
                .or_else(|| {
                    pw_card
                        .available_profiles
                        .iter()
                        .find(|p| p.contains("output:") && p.contains("input:"))
                })
            {
                strategies.push(RepairStrategy {
                    id: "set_duplex_audio_profile".to_string(),
                    title: format!("Switch audio card to duplex profile `{duplex}`"),
                    explanation: "Activates both analog output (speakers/headphones) and analog input (microphone) simultaneously.".to_string(),
                    risk: RepairRiskLevel::Low,
                    requires_privilege: false,
                    requires_reboot_for_full_effect: false,
                    source: "built_in".to_string(),
                    operations: vec![RepairOperation::SetPipeWireProfile {
                        card_name: pw_card.name.clone(),
                        profile: duplex.clone(),
                    }],
                    verification_hint: "Verifies active profile includes both sink and source.".to_string(),
                });
            }
        }
    }

    // Check stale configured default sink (e.g. disconnected Bluetooth sink configured in WirePlumber)
    if let (Some(conf_sink), Some(active_sink)) =
        (&pw.configured_default_sink, pw.sinks.first())
    {
        if conf_sink.starts_with("bluez_") && !active_sink.name.starts_with("bluez_") {
            steps.push(DiagnosticStep {
                layer: "Default Output Target".to_string(),
                status: "warning".to_string(),
                summary: format!(
                    "WirePlumber default sink is pinned to disconnected Bluetooth device `{conf_sink}`"
                ),
                evidence: format!("Active analog sink available: `{}`", active_sink.name),
            });
            if matches!(category, HardwareCategory::Speakers | HardwareCategory::Headphones) {
                strategies.push(RepairStrategy {
                    id: "restore_analog_default_sink".to_string(),
                    title: "Set built-in analog audio as default output sink".to_string(),
                    explanation: "Replaces stale Bluetooth default sink routing with your active analog audio sink.".to_string(),
                    risk: RepairRiskLevel::Low,
                    requires_privilege: false,
                    requires_reboot_for_full_effect: false,
                    source: "built_in".to_string(),
                    operations: vec![RepairOperation::SetPipeWireDefaultNode {
                        node_name: active_sink.name.clone(),
                        media_class: "Audio/Sink".to_string(),
                    }],
                    verification_hint: "Runs speaker test tone through default sink.".to_string(),
                });
            }
        }
    }

    // Category-specific ALSA & Port diagnostics
    match category {
        HardwareCategory::Microphone => {
            if let Some(card) = primary_card {
                let cap_ctl = card.controls.iter().find(|c| c.name == "Capture");
                let int_mic_ctl = card.controls.iter().find(|c| c.name == "Internal Mic");
                let cap_src = card.controls.iter().find(|c| c.name == "Capture Source");
                let int_boost = card.controls.iter().find(|c| c.name == "Internal Mic Boost");
                let mic_boost = card.controls.iter().find(|c| c.name == "Mic Boost");

                let cap_muted = cap_ctl.and_then(|c| c.capture_switch) == Some(false)
                    || cap_ctl.and_then(|c| c.capture_volume_pct) == Some(0);
                let pipewire_src_muted = pw.sources.iter().any(|s| s.is_default && s.muted);
                let zero_boost = int_boost.and_then(|c| c.playback_volume_pct) == Some(0)
                    || mic_boost.and_then(|c| c.playback_volume_pct) == Some(0);

                steps.push(DiagnosticStep {
                    layer: "ALSA & PipeWire Capture Controls".to_string(),
                    status: if cap_muted || pipewire_src_muted {
                        "failed"
                    } else if zero_boost {
                        "warning"
                    } else {
                        "ok"
                    }
                    .to_string(),
                    summary: format!(
                        "Capture={:?}/{:?}%, Capture Source={:?}, Internal Mic Boost={:?}%, Mic Boost={:?}%, PW default source muted={}",
                        cap_ctl.and_then(|c| c.capture_switch),
                        cap_ctl.and_then(|c| c.capture_volume_pct),
                        cap_src.as_ref().and_then(|c| c.enum_value.as_deref()),
                        int_boost.and_then(|c| c.playback_volume_pct),
                        mic_boost.and_then(|c| c.playback_volume_pct),
                        pipewire_src_muted
                    ),
                    evidence: format!(
                        "Internal Mic control: {:?}, Phantom mics: {:?}",
                        int_mic_ctl.map(|c| c.capture_volume_pct),
                        card.phantom_jacks
                    ),
                });

                if cap_muted || pipewire_src_muted || zero_boost {
                    let mut ops = vec![
                        RepairOperation::SetAlsaControl {
                            card_index: card.index,
                            control: "Capture".to_string(),
                            value: "cap 85%".to_string(),
                        },
                    ];
                    if int_boost.is_some() {
                        ops.push(RepairOperation::SetAlsaControl {
                            card_index: card.index,
                            control: "Internal Mic Boost".to_string(),
                            value: "66%".to_string(),
                        });
                    }
                    if mic_boost.is_some() {
                        ops.push(RepairOperation::SetAlsaControl {
                            card_index: card.index,
                            control: "Mic Boost".to_string(),
                            value: "66%".to_string(),
                        });
                    }
                    if let Some(src) = pw.sources.first() {
                        ops.push(RepairOperation::SetPipeWireDefaultNode {
                            node_name: src.name.clone(),
                            media_class: "Audio/Source".to_string(),
                        });
                    }
                    strategies.push(RepairStrategy {
                        id: "unmute_and_boost_alsa_capture".to_string(),
                        title: "Unmute ALSA capture, enable mic boost, and activate default microphone source".to_string(),
                        explanation: "Restores ALSA Capture switch/gain, sets safe +20dB mic boost, and unmutes the PipeWire input source.".to_string(),
                        risk: RepairRiskLevel::Low,
                        requires_privilege: false,
                        requires_reboot_for_full_effect: false,
                        source: "built_in".to_string(),
                        operations: ops,
                        verification_hint: "Runs a live PCM microphone signal test (RMS/peak dBFS).".to_string(),
                    });
                }

                // Offer switching Capture Source if multiple inputs or Conexant phantom mic routing
                if cap_src.is_some() {
                    strategies.push(RepairStrategy {
                        id: "switch_alsa_capture_source_internal".to_string(),
                        title: "Force ALSA Capture Source to Internal Mic and select PipeWire internal mic port".to_string(),
                        explanation: "Resolves silent microphone capture when the codec's Capture Source mux is parked on a disconnected external jack.".to_string(),
                        risk: RepairRiskLevel::Low,
                        requires_privilege: false,
                        requires_reboot_for_full_effect: false,
                        source: "built_in".to_string(),
                        operations: vec![
                            RepairOperation::SetAlsaControl {
                                card_index: card.index,
                                control: "Capture Source".to_string(),
                                value: "Internal Mic".to_string(),
                            },
                            RepairOperation::SetPipeWirePort {
                                device_name: pw.cards.first().map(|c| c.name.clone()).unwrap_or_default(),
                                port_name: "analog-input-internal-mic".to_string(),
                            },
                        ],
                        verification_hint: "Re-tests live audio capture after re-routing.".to_string(),
                    });
                }

                if has_conexant_cx11970 {
                    steps.push(DiagnosticStep {
                        layer: "Conexant CX11970 Codec Quirk Analysis".to_string(),
                        status: "warning".to_string(),
                        summary: "Conexant CX11970 (0x14f120d0) reports Phantom Jacks for Internal Mic and Headset Mic".to_string(),
                        evidence: "The detected Conexant CX11970 codec reports phantom jack routing; compatible systems may need a matching snd_hda_intel model or jack-sense configuration selected for their codec and subsystem ID.".to_string(),
                    });

                    strategies.push(RepairStrategy {
                        id: "conexant_hda_power_save_and_quirk".to_string(),
                        title: "Apply Conexant CX11970 HDA driver configuration (disable power_save sleep & apply jack quirk)".to_string(),
                        explanation: "Writes /etc/modprobe.d/90-kernelbridge-audio.conf (`options snd_hda_intel power_save=0 model=headset-mic`) with automatic backup and rollback.".to_string(),
                        risk: RepairRiskLevel::Medium,
                        requires_privilege: true,
                        requires_reboot_for_full_effect: true,
                        source: "built_in".to_string(),
                        operations: vec![RepairOperation::WriteModprobeConf {
                            filename: "90-kernelbridge-audio.conf".to_string(),
                            content: "# Generated by KernelBridge for the detected Conexant CX11970 codec\noptions snd_hda_intel power_save=0 model=headset-mic\n".to_string(),
                            reload_module: None,
                        }],
                        verification_hint: "Verify codec configuration persisted and re-test live microphone capture.".to_string(),
                    });
                }
            }
        }
        HardwareCategory::Speakers | HardwareCategory::Headphones => {
            if let Some(card) = primary_card {
                let master = card.controls.iter().find(|c| c.name == "Master");
                let speaker = card.controls.iter().find(|c| c.name == "Speaker");
                let headphone = card.controls.iter().find(|c| c.name == "Headphone");
                let any_muted = master.and_then(|c| c.playback_switch) == Some(false)
                    || speaker.and_then(|c| c.playback_switch) == Some(false)
                    || headphone.and_then(|c| c.playback_switch) == Some(false)
                    || pw.sinks.iter().any(|s| s.is_default && s.muted);

                steps.push(DiagnosticStep {
                    layer: "Playback Mixer & Jack Controls".to_string(),
                    status: if any_muted { "failed" } else { "ok" }.to_string(),
                    summary: format!(
                        "Master={:?}/{:?}%, Speaker={:?}/{:?}%, Headphone={:?}/{:?}%",
                        master.and_then(|c| c.playback_switch),
                        master.and_then(|c| c.playback_volume_pct),
                        speaker.and_then(|c| c.playback_switch),
                        speaker.and_then(|c| c.playback_volume_pct),
                        headphone.and_then(|c| c.playback_switch),
                        headphone.and_then(|c| c.playback_volume_pct),
                    ),
                    evidence: format!("Phantom jacks reported by codec: {:?}", card.phantom_jacks),
                });

                if any_muted || matches!(category, HardwareCategory::Speakers | HardwareCategory::Headphones) {
                    let target_port = if matches!(category, HardwareCategory::Headphones) {
                        "analog-output-headphones"
                    } else {
                        "analog-output-speaker"
                    };
                    let mut ops = vec![
                        RepairOperation::SetAlsaControl {
                            card_index: card.index,
                            control: "Master".to_string(),
                            value: "unmute 75%".to_string(),
                        },
                        RepairOperation::SetAlsaControl {
                            card_index: card.index,
                            control: if matches!(category, HardwareCategory::Headphones) {
                                "Headphone".to_string()
                            } else {
                                "Speaker".to_string()
                            },
                            value: "unmute 85%".to_string(),
                        },
                    ];
                    if let Some(pw_card) = pw.cards.first() {
                        ops.push(RepairOperation::SetPipeWirePort {
                            device_name: pw_card.name.clone(),
                            port_name: target_port.to_string(),
                        });
                    }
                    strategies.push(RepairStrategy {
                        id: format!("repair_playback_{target_port}"),
                        title: format!("Unmute ALSA playback and route audio to `{target_port}`"),
                        explanation: "Unmutes Master and output stage in ALSA, forces the PipeWire port, and clears sink mute.".to_string(),
                        risk: RepairRiskLevel::Low,
                        requires_privilege: false,
                        requires_reboot_for_full_effect: false,
                        source: "built_in".to_string(),
                        operations: ops,
                        verification_hint: "Plays a stereo Left/Right speaker test chime.".to_string(),
                    });
                }

                if has_conexant_cx11970 && matches!(category, HardwareCategory::Headphones) {
                    strategies.push(RepairStrategy {
                        id: "conexant_headphone_jack_quirk".to_string(),
                        title: "Configure Conexant CX11970 jack detection & headset mic support".to_string(),
                        explanation: "Applies `options snd_hda_intel model=headset-mic power_save=0` so 3.5mm TRRS headphones and headset microphones detect reliably instead of Phantom Jack fallback.".to_string(),
                        risk: RepairRiskLevel::Medium,
                        requires_privilege: true,
                        requires_reboot_for_full_effect: true,
                        source: "built_in".to_string(),
                        operations: vec![RepairOperation::WriteModprobeConf {
                            filename: "90-kernelbridge-audio.conf".to_string(),
                            content: "# Generated by KernelBridge for Conexant CX11970 headphone/headset jack\noptions snd_hda_intel power_save=0 model=headset-mic\n".to_string(),
                            reload_module: None,
                        }],
                        verification_hint: "Check headphone detection and play test tone.".to_string(),
                    });
                }
            }
        }
        _ => {}
    }

    let healthy = steps.iter().all(|s| s.status == "ok");
    let problem_summary = if healthy {
        "Audio services, profile, and mixer controls appear active — run the live hardware test to confirm real signal.".to_string()
    } else {
        steps
            .iter()
            .find(|s| s.status != "ok")
            .map(|s| s.summary.clone())
            .unwrap_or_else(|| "Audio configuration issue detected.".to_string())
    };

    DiagnosisReport {
        category,
        healthy,
        problem_summary: problem_summary.clone(),
        root_cause: problem_summary,
        steps,
        strategies,
        hardware_gap_explanation: None,
    }
}

pub fn verify_audio_repair(category: &HardwareCategory) -> VerificationOutcome {
    let pw = inspect_pipewire();
    let alsa = inspect_alsa_hardware();

    let services_ok = pw.pipewire_active && pw.pipewire_pulse_active && pw.wireplumber_active;
    if !services_ok {
        return VerificationOutcome {
            passed: false,
            summary: "PipeWire/WirePlumber services are still not all active.".to_string(),
            details: format!(
                "pipewire={}, pipewire-pulse={}, wireplumber={}",
                pw.pipewire_active, pw.pipewire_pulse_active, pw.wireplumber_active
            ),
        };
    }

    match category {
        HardwareCategory::Microphone => {
            let unmuted = alsa
                .first()
                .and_then(|c| c.controls.iter().find(|m| m.name == "Capture"))
                .and_then(|m| m.capture_switch)
                .unwrap_or(false);
            let pw_unmuted = !pw.sources.iter().any(|s| s.is_default && s.muted);
            let passed = unmuted && pw_unmuted;
            VerificationOutcome {
                passed,
                summary: if passed {
                    "ALSA capture and PipeWire input source are unmuted and active. Run the live microphone test below to confirm real audio capture.".to_string()
                } else {
                    "Microphone capture controls remain muted or inactive.".to_string()
                },
                details: format!("ALSA capture unmuted={unmuted}, PipeWire source unmuted={pw_unmuted}"),
            }
        }
        _ => {
            let unmuted = !pw.sinks.iter().any(|s| s.is_default && s.muted);
            VerificationOutcome {
                passed: unmuted && !pw.sinks.is_empty(),
                summary: if unmuted && !pw.sinks.is_empty() {
                    "Audio output sink is active and unmuted. Run the speaker/headphone chime test to confirm sound.".to_string()
                } else {
                    "No unmuted audio output sink is active.".to_string()
                },
                details: format!("Active sinks: {}", pw.sinks.len()),
            }
        }
    }
}
