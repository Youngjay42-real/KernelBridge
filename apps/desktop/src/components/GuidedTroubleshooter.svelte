<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    DiagnosisReport,
    DiscoveryOutcome,
    HardwareCategory,
    MicTestResult,
    RepairStrategy,
    RepairTransactionResult,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  let {
    initialCategory = null,
    onNavigate,
    onClose,
  }: {
    initialCategory?: HardwareCategory | null;
    onNavigate: (view: string) => void;
    onClose: () => void;
  } = $props();

  const categories: {
    id: HardwareCategory;
    title: string;
    icon: string;
    subtitle: string;
  }[] = [
    {
      id: "special_keys",
      title: "Physical Buttons & Special Keys",
      icon: "keyboard",
      subtitle: "Side volume rocker, F12 calendar, F2 privacy, mic mute, call controls",
    },
    {
      id: "microphone",
      title: "Microphone Is Silent or Not Capturing",
      icon: "mic",
      subtitle: "Internal mic array, 3.5mm headset jack, codec phantom routing",
    },
    {
      id: "speakers",
      title: "Speakers or Headphones Have No Sound",
      icon: "speaker",
      subtitle: "No audio playback, incorrect output target, muted channels",
    },
    {
      id: "privacy_screen",
      title: "Hardware Privacy Screen Not Working",
      icon: "shield",
      subtitle: "Panel privacy mode not toggling via DRM or WMI hotkeys",
    },
    {
      id: "fingerprint",
      title: "Fingerprint Reader Not Working",
      icon: "fingerprint",
      subtitle: "Sensor identification, driver support, libfprint service & PAM login",
    },
    {
      id: "facial_recognition",
      title: "Webcam or Facial Recognition (Howdy)",
      icon: "camera",
      subtitle: "V4L2 video nodes, infrared greyscale sensor & local face unlock",
    },
    {
      id: "wifi",
      title: "Wi-Fi or Bluetooth Not Working",
      icon: "wifi",
      subtitle: "RFKill soft/hard radio blocks, NetworkManager, driver power saving",
    },
    {
      id: "graphics",
      title: "Graphics / GPU Driver Not Working",
      icon: "gpu",
      subtitle: "NVIDIA nouveau vs proprietary driver, AMD amdgpu firmware, hybrid PRIME laptops",
    },
    {
      id: "power_suspend",
      title: "Battery Drain During Sleep / Suspend",
      icon: "battery",
      subtitle: "Kernel s2idle vs deep S3 sleep mode configuration",
    },
  ];

  let selectedCat = $state<HardwareCategory | null>(null);
  let step = $state<1 | 2 | 3>(1);
  let diagnosing = $state(false);
  let diagnosis = $state<DiagnosisReport | null>(null);
  let applying = $state(false);
  let progressMsg = $state("");
  let lastResult = $state<RepairTransactionResult | null>(null);
  let errorMsg = $state("");

  // Testing states
  let discovering = $state(false);
  let discovery = $state<DiscoveryOutcome | null>(null);
  let micTesting = $state(false);
  let micResult = $state<MicTestResult | null>(null);
  let chimePlaying = $state(false);

  onMount(() => {
    const unlisten = listen<{ stage: string; message: string }>(
      "repair-progress",
      (ev) => {
        progressMsg = ev.payload.message;
      }
    );
    if (initialCategory) {
      startDiagnosis(initialCategory);
    }
    return () => {
      unlisten.then((u) => u());
    };
  });

  async function startDiagnosis(cat: HardwareCategory) {
    selectedCat = cat;
    step = 2;
    diagnosing = true;
    diagnosis = null;
    lastResult = null;
    errorMsg = "";
    try {
      diagnosis = await api.diagnoseCategory({ category: cat });
    } catch (e) {
      errorMsg = String(e);
    } finally {
      diagnosing = false;
    }
  }

  async function applyRepair(strategy: RepairStrategy) {
    if (!selectedCat) return;
    applying = true;
    errorMsg = "";
    progressMsg = "Backing up configuration...";
    try {
      const res = await api.applyRepairStrategy(selectedCat, strategy);
      lastResult = res;
      step = 3;
    } catch (e) {
      errorMsg = String(e);
    } finally {
      applying = false;
      progressMsg = "";
    }
  }

  async function undoRepair() {
    if (!lastResult) return;
    try {
      const msg = await api.rollbackRepairTransaction(lastResult.transaction_id);
      lastResult = {
        ...lastResult,
        rolled_back: true,
        verified: false,
        message: `Restored previous settings: ${msg}`,
      };
      if (selectedCat) {
        diagnosis = await api.diagnoseCategory({ category: selectedCat });
      }
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function runButtonDiscovery() {
    discovering = true;
    try {
      discovery = await api.discoverSpecialButton(6000, true);
    } catch (e) {
      errorMsg = String(e);
    } finally {
      discovering = false;
    }
  }

  async function runMicTest() {
    micTesting = true;
    try {
      micResult = await api.sampleMicLive(1400);
    } catch (e) {
      errorMsg = String(e);
    } finally {
      micTesting = false;
    }
  }

  async function runSpeakerTone() {
    chimePlaying = true;
    try {
      await api.playSpeakerTone("both");
    } catch (e) {
      errorMsg = String(e);
    } finally {
      chimePlaying = false;
    }
  }
</script>

<div class="page-container">
  <!-- Troubleshooter Header -->
  <div class="card">
    <div class="row-between">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <h2>Guided Hardware Troubleshooter</h2>
          <span class="badge badge-primary">Step {step} of 3</span>
        </div>
        <p class="subtext">
          Select what isn't working — KernelBridge diagnoses the failure internally and applies verified fixes with automatic rollback.
        </p>
      </div>

      <button class="btn btn-sm" onclick={onClose}>
        <Icon name="cross" size={14} />
        Exit Troubleshooter
      </button>
    </div>

    <!-- Stepper indicator -->
    <div class="row" style="margin-top: 16px; gap: 8px; border-top: 1px solid var(--border-muted); padding-top: 12px;">
      <button
        class="badge {step === 1 ? 'badge-primary' : 'badge-ok'}"
        onclick={() => (step = 1)}
        style="cursor: pointer;"
      >
        1. Select Hardware
      </button>
      <Icon name="chevron-right" size={12} />
      <span class="badge {step === 2 ? 'badge-primary' : step === 3 ? 'badge-ok' : ''}">
        2. Diagnosis & Fix
      </span>
      <Icon name="chevron-right" size={12} />
      <span class="badge {step === 3 ? 'badge-primary' : ''}">
        3. Live Verification
      </span>
    </div>
  </div>

  {#if errorMsg}
    <div class="banner banner-danger">
      <div class="row">
        <Icon name="alert" size={18} />
        <span>{errorMsg}</span>
      </div>
    </div>
  {/if}

  <!-- STEP 1: Select Component -->
  {#if step === 1}
    <div class="col" style="gap: 12px;">
      <h3>Which component isn't working properly?</h3>
      <div class="grid-2">
        {#each categories as cat}
          <div
            class="card card-interactive row"
            style="gap: 14px; padding: 16px;"
            onclick={() => startDiagnosis(cat.id)}
            role="button"
            tabindex="0"
            onkeydown={(e) => e.key === "Enter" && startDiagnosis(cat.id)}
          >
            <div class="brand-logo" style="width: 36px; height: 36px; min-width: 36px; background: var(--bg-inset); border: 1px solid var(--border);">
              <Icon name={cat.icon} size={18} />
            </div>

            <div class="col" style="gap: 2px; flex: 1;">
              <strong>{cat.title}</strong>
              <span class="subtext">{cat.subtitle}</span>
            </div>

            <Icon name="chevron-right" size={16} />
          </div>
        {/each}
      </div>
    </div>
  {/if}

  <!-- STEP 2: Diagnosis & Solution -->
  {#if step === 2}
    {#if diagnosing}
      <div class="card col" style="align-items: center; justify-content: center; padding: 48px; gap: 12px;">
        <Icon name="refresh" size={24} class="spin" />
        <strong>Investigating hardware, drivers, and system interfaces...</strong>
        <p class="subtext">Checking ACPI tables, kernel module parameters, ALSA controls, and PipeWire routing.</p>
      </div>
    {:else if diagnosis}
      <div class="col" style="gap: 16px;">
        <!-- Diagnosis Summary Card -->
        <div class="card col" style="gap: 12px;">
          <div class="row-between">
            <div class="col" style="gap: 4px;">
              <span class="subtext" style="font-size: 11px; text-transform: uppercase; letter-spacing: 0.05em;">DIAGNOSTIC FINDING</span>
              <h3>{diagnosis.problem_summary}</h3>
            </div>
            <span class="badge {diagnosis.healthy ? 'badge-ok' : 'badge-warn'}">
              {diagnosis.healthy ? "No Critical Fault" : "Fix Required"}
            </span>
          </div>

          {#if diagnosis.hardware_gap_explanation}
            <div class="banner banner-warning" style="margin-top: 4px;">
              <div class="col" style="gap: 4px;">
                <strong>Hardware Compatibility Notice:</strong>
                <span class="subtext">{diagnosis.hardware_gap_explanation}</span>
              </div>
            </div>
          {/if}
        </div>

        <!-- Available Repairs -->
        {#if diagnosis.strategies.length > 0}
          <div class="col" style="gap: 10px;">
            <h3>Verified Repair Actions</h3>
            {#each diagnosis.strategies as strat}
              <div class="card row-between" style="padding: 18px;">
                <div class="col" style="gap: 4px; flex: 1; padding-right: 16px;">
                  <div class="row" style="gap: 8px;">
                    <strong>{strat.title}</strong>
                    {#if strat.requires_privilege}
                      <span class="badge badge-warn">Requires Polkit Auth</span>
                    {/if}
                    {#if strat.requires_reboot_for_full_effect}
                      <span class="badge">Reboot Recommended</span>
                    {/if}
                  </div>
                  <p class="subtext">{strat.explanation}</p>
                </div>

                <button
                  class="btn btn-primary"
                  disabled={applying}
                  onclick={() => applyRepair(strat)}
                >
                  <Icon name="wrench" size={14} />
                  {applying ? "Applying Fix..." : "Apply Repair"}
                </button>
              </div>
            {/each}
          </div>
        {:else if !diagnosis.healthy}
          <div class="card col" style="gap: 10px;">
            <h3>Manual Investigation Options</h3>
            <p class="subtext">No automated one-click repair is available for this state. You can inspect the component in detail below:</p>
            <div class="row">
              {#if selectedCat === "special_keys"}
                <button class="btn btn-primary" onclick={() => onNavigate("special_keys")}>
                  Open Special Keys Studio
                </button>
              {:else if selectedCat === "microphone" || selectedCat === "speakers"}
                <button class="btn btn-primary" onclick={() => onNavigate("audio")}>
                  Open Audio Workshop & Mixer
                </button>
              {:else}
                <button class="btn btn-primary" onclick={() => onNavigate("hardware")}>
                  Open Hardware Details
                </button>
              {/if}
            </div>
          </div>
        {/if}

        {#if progressMsg}
          <div class="banner banner-warning">
            <div class="row">
              <Icon name="refresh" size={16} class="spin" />
              <span>{progressMsg}</span>
            </div>
          </div>
        {/if}

        <!-- Technical Inspection Drawer -->
        <details class="card" style="padding: 14px 18px; cursor: pointer;">
          <summary class="row-between" style="font-weight: 500;">
            <span>Technical Inspection Trace ({diagnosis.steps.length} checks)</span>
            <Icon name="chevron-down" size={14} />
          </summary>
          <div class="col" style="gap: 8px; margin-top: 14px;">
            {#each diagnosis.steps as st}
              <div class="card-inset col" style="gap: 4px;">
                <div class="row-between">
                  <strong>{st.layer}</strong>
                  <span class="badge {st.status === 'ok' ? 'badge-ok' : st.status === 'failed' ? 'badge-danger' : 'badge-warn'}">
                    {st.status.toUpperCase()}
                  </span>
                </div>
                <div>{st.summary}</div>
                <div class="mono subtext" style="font-size: 11px;">{st.evidence}</div>
              </div>
            {/each}
          </div>
        </details>
      </div>
    {/if}
  {/if}

  <!-- STEP 3: Verification & Test -->
  {#if step === 3 && lastResult}
    <div class="col" style="gap: 16px;">
      {#if lastResult.applied && !lastResult.rolled_back}
        <div class="card" style="border-left: 4px solid var(--accent-success);">
          <div class="row-between">
            <div class="col" style="gap: 4px;">
              <div class="row" style="gap: 8px;">
                <span class="badge {lastResult.verified ? 'badge-ok' : 'badge-warn'}">
                  <Icon name={lastResult.verified ? "check" : "alert"} size={12} />
                  {lastResult.verified ? "Repair Applied & Verified" : "Repair Applied — Not Yet Verified"}
                </span>
                <h3 style="color: {lastResult.verified ? 'var(--accent-success-bright)' : 'var(--accent-warning-bright)'};">
                  {lastResult.verified
                    ? "The change is in place and its verification passed."
                    : "The change is in place, but functionality was not automatically verified."}
                </h3>
              </div>
              <p class="subtext">{lastResult.message}</p>
              {#if lastResult.verification}
                <p class="subtext mono" style="font-size: 11.5px;">{lastResult.verification.summary}</p>
              {/if}
            </div>

            <button class="btn btn-danger btn-sm" onclick={undoRepair}>
              <Icon name="undo" size={13} />
              Undo This Repair
            </button>
          </div>
        </div>

        <!-- Component-Specific Live Verification Action -->
        <div class="card col" style="gap: 14px;">
          <h3>Immediate Hardware Test</h3>

          {#if selectedCat === "microphone"}
            <div class="col" style="gap: 10px;">
              <p class="subtext">Click below and speak into your microphone to verify real audio capture:</p>
              <div class="row" style="gap: 12px;">
                <button class="btn btn-primary" disabled={micTesting} onclick={runMicTest}>
                  <Icon name="mic" size={14} />
                  {micTesting ? "Listening (1.4s)..." : "Test Microphone Live"}
                </button>
                {#if micResult}
                  <span class="badge {micResult.signal_detected ? 'badge-ok' : 'badge-danger'}">
                    {micResult.signal_detected ? "Audio Verified" : "No Audio Detected"}
                    ({micResult.rms_dbfs.toFixed(1)} dBFS)
                  </span>
                {/if}
              </div>

              {#if micResult}
                <div class="vu-meter-bar">
                  <div class="vu-meter-fill" style="width: {Math.min(100, Math.round(micResult.peak_level * 100))}%"></div>
                </div>
                <span class="subtext">{micResult.summary}</span>
              {/if}
            </div>

          {:else if selectedCat === "speakers"}
            <div class="col" style="gap: 10px;">
              <p class="subtext">Play a test chime to verify sound from your speakers:</p>
              <div class="row">
                <button class="btn btn-primary" disabled={chimePlaying} onclick={runSpeakerTone}>
                  <Icon name="speaker" size={14} />
                  {chimePlaying ? "Playing..." : "Play Stereo Test Chime"}
                </button>
              </div>
            </div>

          {:else if selectedCat === "special_keys"}
            <div class="col" style="gap: 10px;">
              <p class="subtext">Press the physical button on your laptop now to verify kernel events:</p>
              <div class="row">
                <button class="btn btn-primary" disabled={discovering} onclick={runButtonDiscovery}>
                  <Icon name="keyboard" size={14} />
                  {discovering ? "Listening (press button now)..." : "Start Live Button Capture"}
                </button>
              </div>

              {#if discovery}
                <div class="card-inset col" style="gap: 4px;">
                  <div class="row-between">
                    <strong>{discovery.summary}</strong>
                    <span class="badge {discovery.captured ? 'badge-ok' : 'badge-warn'}">{discovery.method}</span>
                  </div>
                  <span class="subtext">{discovery.actionable_next_step}</span>
                </div>
              {/if}
            </div>

          {:else}
            <div class="col" style="gap: 6px;">
              <p class="subtext">
                Configuration saved. Automatic functional verification is not available for this
                device class, so test the hardware yourself before relying on it.
                {#if lastResult.requires_reboot}A reboot is required for the change to take full effect.{/if}
              </p>
            </div>
          {/if}
        </div>

        <div class="row-between">
          <button class="btn" onclick={() => (step = 1)}>
            Troubleshoot Another Device
          </button>
          <button class="btn btn-primary" onclick={onClose}>
            Done (Return to Workshop)
          </button>
        </div>
      {:else}
        <div class="card col" style="gap: 10px;">
          <div class="row-between">
            <h3 style="color: var(--accent-warning-bright);">Repair rolled back or incomplete</h3>
            <button class="btn btn-sm" onclick={() => (step = 2)}>Try Again</button>
          </div>
          <p class="subtext">{lastResult.message}</p>
        </div>
      {/if}
    </div>
  {/if}
</div>
