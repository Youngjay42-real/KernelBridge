<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    AudioMixerState,
    DiagnosisReport,
    HardwareCategory,
    MicTestResult,
    RepairStrategy,
    RepairTransactionResult,
    SpeakerTestResult,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  let {
    initialTab = "tests",
    initialCategory = null,
  }: {
    initialTab?: "tests" | "mixer";
    initialCategory?: HardwareCategory | null;
  } = $props();

  let activeTab = $state<"tests" | "mixer">("tests");
  let category = $state<HardwareCategory>("microphone");

  let diagnosis = $state<DiagnosisReport | null>(null);
  let mixer = $state<AudioMixerState | null>(null);

  let micTesting = $state(false);
  let micResult = $state<MicTestResult | null>(null);
  let spkResult = $state<SpeakerTestResult | null>(null);
  let chimeChannel = $state<string>("");
  let lastResult = $state<RepairTransactionResult | null>(null);
  let errorMsg = $state("");

  onMount(async () => {
    activeTab = initialTab;
    if (initialCategory) category = initialCategory;
    await loadCategory(category);
  });

  async function loadCategory(cat: HardwareCategory) {
    category = cat;
    errorMsg = "";
    try {
      const [diag, mix] = await Promise.all([
        api.diagnoseCategory({ category: cat }),
        api.audioMixerState(),
      ]);
      diagnosis = diag;
      mixer = mix;
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function applyAudioRepair(strat: RepairStrategy) {
    errorMsg = "";
    try {
      lastResult = await api.applyRepairStrategy(category, strat);
      await loadCategory(category);
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function undoAudioRepair() {
    if (!lastResult) return;
    try {
      await api.rollbackRepairTransaction(lastResult.transaction_id);
      lastResult = null;
      await loadCategory(category);
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function runMicTest() {
    micTesting = true;
    errorMsg = "";
    try {
      micResult = await api.sampleMicLive(1400);
    } catch (e) {
      errorMsg = String(e);
    } finally {
      micTesting = false;
    }
  }

  async function runSpeakerTone(ch: "left" | "right" | "both") {
    chimeChannel = ch;
    errorMsg = "";
    try {
      spkResult = await api.playSpeakerTone(ch);
    } catch (e) {
      errorMsg = String(e);
    } finally {
      setTimeout(() => (chimeChannel = ""), 1200);
    }
  }

  async function updateNodeVol(name: string, cls: string, val: number) {
    await api.audioSetNodeVolume(name, cls, val);
    mixer = await api.audioMixerState();
  }

  async function toggleNodeMute(name: string, cls: string, muted: boolean) {
    await api.audioSetNodeMute(name, cls, !muted);
    mixer = await api.audioMixerState();
  }

  async function setDefaultNode(name: string, cls: string) {
    await api.audioSetDefaultNode(name, cls);
    mixer = await api.audioMixerState();
  }

  async function updateStreamVol(id: number, dir: string, val: number) {
    await api.audioSetStreamVolume(id, dir, val);
    mixer = await api.audioMixerState();
  }

  async function toggleStreamMute(id: number, dir: string, muted: boolean) {
    await api.audioSetStreamMute(id, dir, !muted);
    mixer = await api.audioMixerState();
  }
</script>

<div class="page-container">
  <!-- Audio Header -->
  <div class="card">
    <div class="row-between">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <Icon name="speaker" size={20} />
          <h2>Audio Repair Engine & System Mixer</h2>
        </div>
        <p class="subtext">
          ALSA and HDA codec diagnosis, real PCM microphone verification, stereo channel testing, and per-app PipeWire mixing for the detected audio hardware.
        </p>
      </div>

      <!-- Tab Switcher -->
      <div class="row" style="gap: 6px;">
        <button
          class="btn {activeTab === 'tests' ? 'btn-primary' : ''}"
          onclick={() => (activeTab = "tests")}
        >
          <Icon name="wrench" size={14} />
          Hardware Diagnostics & Tests
        </button>
        <button
          class="btn {activeTab === 'mixer' ? 'btn-primary' : ''}"
          onclick={() => (activeTab = "mixer")}
        >
          <Icon name="speaker" size={14} />
          Audio Mixer
        </button>
      </div>
    </div>
  </div>

  {#if errorMsg}
    <div class="banner banner-danger">
      <div class="row">
        <Icon name="alert" size={16} />
        <span>{errorMsg}</span>
      </div>
    </div>
  {/if}

  {#if activeTab === "tests"}
    <!-- Hardware Test Sub-Selector -->
    <div class="card row-between" style="padding: 12px 18px;">
      <div class="row" style="gap: 8px;">
        <span class="subtext">Focus Subsystem:</span>
        <button
          class="btn btn-sm {category === 'microphone' ? 'btn-primary' : ''}"
          onclick={() => loadCategory("microphone")}
        >
          <Icon name="mic" size={13} />
          Microphone Input
        </button>
        <button
          class="btn btn-sm {category === 'speakers' ? 'btn-primary' : ''}"
          onclick={() => loadCategory("speakers")}
        >
          <Icon name="speaker" size={13} />
          Built-in Speakers
        </button>
        <button
          class="btn btn-sm {category === 'headphones' ? 'btn-primary' : ''}"
          onclick={() => loadCategory("headphones")}
        >
          <Icon name="headphones" size={13} />
          3.5mm Headphone & Headset Jack
        </button>
      </div>

      <button class="btn btn-sm" onclick={() => loadCategory(category)}>
        <Icon name="refresh" size={12} />
        Refresh Audio State
      </button>
    </div>

    <!-- Live Testing Station -->
    <div class="grid-2">
      <!-- Mic Capture Station -->
      <div class="card col" style="gap: 12px;">
        <div class="row-between">
          <div class="row" style="gap: 6px;">
            <Icon name="mic" size={16} />
            <strong>Live Microphone Test Station</strong>
          </div>
          <button class="btn btn-primary btn-sm" disabled={micTesting} onclick={runMicTest}>
            {micTesting ? "Listening (1.4s)..." : "Start Live Voice Capture"}
          </button>
        </div>

        <p class="subtext">
          Samples raw PCM frames directly from the active PipeWire audio source and analyzes peak level and RMS dBFS.
        </p>

        {#if micResult}
          <div class="col" style="gap: 6px;">
            <div class="vu-meter-bar">
              <div class="vu-meter-fill" style="width: {Math.min(100, Math.round(micResult.peak_level * 100))}%"></div>
            </div>

            <div class="row-between">
              <span class="badge {micResult.signal_detected ? 'badge-ok' : 'badge-danger'}">
                {micResult.signal_detected ? "Audio Verified" : "Silent (No Signal)"}
              </span>
              <span class="mono subtext">
                Peak: {(micResult.peak_level * 100).toFixed(1)}% | RMS: {micResult.rms_dbfs.toFixed(1)} dBFS
              </span>
            </div>
            <div class="subtext" style="font-size: 12px;">{micResult.summary}</div>
          </div>
        {:else}
          <div class="card-inset subtext" style="text-align: center; padding: 16px;">
            Click "Start Live Voice Capture" and speak toward your laptop.
          </div>
        {/if}
      </div>

      <!-- Speaker / Headphone Playback Station -->
      <div class="card col" style="gap: 12px;">
        <div class="row-between">
          <div class="row" style="gap: 6px;">
            <Icon name="speaker" size={16} />
            <strong>Speaker & Stereo Channel Test</strong>
          </div>
          {#if chimeChannel}
            <span class="badge badge-primary">Playing {chimeChannel.toUpperCase()}...</span>
          {/if}
        </div>

        <p class="subtext">
          Generates a clean PCM stereo frequency chime to confirm physical left/right speaker and headphone output.
        </p>

        <div class="row" style="gap: 8px; margin-top: 4px;">
          <button class="btn" style="flex: 1;" onclick={() => runSpeakerTone("left")}>
            Play Left Channel
          </button>
          <button class="btn" style="flex: 1;" onclick={() => runSpeakerTone("right")}>
            Play Right Channel
          </button>
          <button class="btn btn-primary" style="flex: 1;" onclick={() => runSpeakerTone("both")}>
            Stereo Chime
          </button>
        </div>

        {#if spkResult}
          <div class="card-inset subtext" style="font-size: 12px;">
            {spkResult.summary}
          </div>
        {/if}
      </div>
    </div>

    <!-- Diagnosis & Verified Strategies -->
    {#if diagnosis}
      <div class="card col" style="gap: 14px;">
        <div class="row-between">
          <div class="col" style="gap: 2px;">
            <h3>Subsystem Diagnosis</h3>
            <p class="subtext">{diagnosis.problem_summary}</p>
          </div>
          <span class="badge {diagnosis.healthy ? 'badge-ok' : 'badge-warn'}">
            {diagnosis.healthy ? "Configuration Ready" : "Quirk / Action Recommended"}
          </span>
        </div>

        {#if lastResult}
          <div class="banner {lastResult.verified ? 'banner-success' : 'banner-warning'}">
            <div class="row">
              <Icon name="check" size={16} />
              <span>{lastResult.message}</span>
            </div>
            <button class="btn btn-danger btn-sm" onclick={undoAudioRepair}>
              Undo Repair
            </button>
          </div>
        {/if}

        {#if diagnosis.strategies.length > 0}
          <div class="col" style="gap: 8px;">
            <strong>Verified Hardware & Audio Routing Fixes:</strong>
            {#each diagnosis.strategies as strat}
              <div class="card-inset row-between">
                <div class="col" style="gap: 2px; flex: 1; padding-right: 14px;">
                  <div class="row" style="gap: 8px;">
                    <strong>{strat.title}</strong>
                    {#if strat.requires_privilege}
                      <span class="badge badge-warn">Polkit Required</span>
                    {/if}
                    {#if strat.requires_reboot_for_full_effect}
                      <span class="badge">Reboot to Reload Driver</span>
                    {/if}
                  </div>
                  <span class="subtext">{strat.explanation}</span>
                </div>
                <button class="btn btn-primary btn-sm" onclick={() => applyAudioRepair(strat)}>
                  Apply Fix
                </button>
              </div>
            {/each}
          </div>
        {/if}

        <!-- Technical Checks -->
        <details class="card-inset col" style="gap: 8px; cursor: pointer;">
          <summary class="row-between">
            <span style="font-size: 12px; font-weight: 500;">Inspect ALSA Codec & PipeWire State ({diagnosis.steps.length} checks)</span>
            <Icon name="chevron-down" size={13} />
          </summary>
          <div class="col" style="gap: 6px; margin-top: 10px;">
            {#each diagnosis.steps as st}
              <div class="card-inset col" style="gap: 2px; font-size: 12px;">
                <div class="row-between">
                  <strong>{st.layer}</strong>
                  <span class="badge {st.status === 'ok' ? 'badge-ok' : st.status === 'failed' ? 'badge-danger' : 'badge-warn'}">
                    {st.status}
                  </span>
                </div>
                <div>{st.summary}</div>
                <div class="mono subtext" style="font-size: 10.5px;">{st.evidence}</div>
              </div>
            {/each}
          </div>
        </details>
      </div>
    {/if}
  {/if}

  {#if activeTab === "mixer" && mixer}
    <!-- Master Devices Grid -->
    <div class="grid-2">
      <!-- Output Devices -->
      <div class="card col" style="gap: 12px;">
        <div class="row-between">
          <div class="row" style="gap: 6px;">
            <Icon name="speaker" size={16} />
            <strong>Output Devices (Sinks)</strong>
          </div>
        </div>

        <div class="col" style="gap: 10px;">
          {#each mixer.sinks as s}
            <div class="card-inset col" style="gap: 8px;">
              <div class="row-between">
                <div>
                  <strong>{s.description}</strong>
                  {#if s.is_default}
                    <span class="badge badge-ok" style="margin-left: 6px;">Default</span>
                  {/if}
                </div>

                <div class="row" style="gap: 6px;">
                  {#if !s.is_default}
                    <button class="btn btn-sm" onclick={() => setDefaultNode(s.name, "Audio/Sink")}>
                      Set Default
                    </button>
                  {/if}
                  <button
                    class="btn btn-sm {s.muted ? 'btn-danger' : ''}"
                    onclick={() => toggleNodeMute(s.name, "Audio/Sink", s.muted)}
                  >
                    <Icon name={s.muted ? "volume-x" : "speaker"} size={13} />
                    {s.muted ? "Unmute" : "Mute"}
                  </button>
                </div>
              </div>

              <div class="row" style="gap: 12px;">
                <input
                  type="range"
                  min="0"
                  max="120"
                  value={s.volume_pct}
                  style="flex: 1;"
                  onchange={(e) => updateNodeVol(s.name, "Audio/Sink", Number((e.target as HTMLInputElement).value))}
                />
                <span class="mono subtext" style="width: 44px; text-align: right;">{s.volume_pct}%</span>
              </div>
            </div>
          {/each}
        </div>
      </div>

      <!-- Input Devices -->
      <div class="card col" style="gap: 12px;">
        <div class="row-between">
          <div class="row" style="gap: 6px;">
            <Icon name="mic" size={16} />
            <strong>Input Devices (Microphones)</strong>
          </div>
        </div>

        <div class="col" style="gap: 10px;">
          {#each mixer.sources as src}
            <div class="card-inset col" style="gap: 8px;">
              <div class="row-between">
                <div>
                  <strong>{src.description}</strong>
                  {#if src.is_default}
                    <span class="badge badge-ok" style="margin-left: 6px;">Default</span>
                  {/if}
                </div>

                <div class="row" style="gap: 6px;">
                  {#if !src.is_default}
                    <button class="btn btn-sm" onclick={() => setDefaultNode(src.name, "Audio/Source")}>
                      Set Default
                    </button>
                  {/if}
                  <button
                    class="btn btn-sm {src.muted ? 'btn-danger' : ''}"
                    onclick={() => toggleNodeMute(src.name, "Audio/Source", src.muted)}
                  >
                    <Icon name={src.muted ? "mic-off" : "mic"} size={13} />
                    {src.muted ? "Unmute" : "Mute"}
                  </button>
                </div>
              </div>

              <div class="row" style="gap: 12px;">
                <input
                  type="range"
                  min="0"
                  max="120"
                  value={src.volume_pct}
                  style="flex: 1;"
                  onchange={(e) => updateNodeVol(src.name, "Audio/Source", Number((e.target as HTMLInputElement).value))}
                />
                <span class="mono subtext" style="width: 44px; text-align: right;">{src.volume_pct}%</span>
              </div>
            </div>
          {/each}
        </div>
      </div>
    </div>

    <!-- Per-Application Streams -->
    <div class="card col" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 6px;">
          <Icon name="speaker" size={16} />
          <strong>Active Application Streams ({mixer.streams.length})</strong>
        </div>
      </div>

      {#if mixer.streams.length === 0}
        <div class="card-inset subtext" style="text-align: center; padding: 20px;">
          No applications are currently playing or capturing sound.
        </div>
      {:else}
        <div class="col" style="gap: 8px;">
          {#each mixer.streams as st}
            <div class="card-inset row-between" style="padding: 10px 14px;">
              <div class="row" style="gap: 10px;">
                <div class="brand-logo" style="width: 26px; height: 26px; background: var(--bg-card);">
                  <Icon name={st.direction === "playback" ? "speaker" : "mic"} size={14} />
                </div>
                <div>
                  <strong>{st.app_name}</strong>
                  <span class="subtext" style="font-size: 11.5px; margin-left: 6px;">
                    ({st.direction}{st.media_name ? ` · ${st.media_name}` : ''})
                  </span>
                </div>
              </div>

              <div class="row" style="min-width: 260px; gap: 12px;">
                <input
                  type="range"
                  min="0"
                  max="120"
                  value={st.volume_pct}
                  style="flex: 1;"
                  onchange={(e) => updateStreamVol(st.id, st.direction, Number((e.target as HTMLInputElement).value))}
                />
                <span class="mono subtext" style="width: 36px;">{st.volume_pct}%</span>
                <button
                  class="btn btn-sm {st.muted ? 'btn-danger' : ''}"
                  onclick={() => toggleStreamMute(st.id, st.direction, st.muted)}
                >
                  {st.muted ? "Unmute" : "Mute"}
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>
