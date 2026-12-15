<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    DiagnosisReport,
    HardwareCategory,
    PrivacyScreenStatus,
    RepairStrategy,
    WifiProbeReport,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  let privacy = $state<PrivacyScreenStatus | null>(null);
  let fpDiag = $state<DiagnosisReport | null>(null);
  let faceDiag = $state<DiagnosisReport | null>(null);
  let wifiDiag = $state<DiagnosisReport | null>(null);
  let gpuDiag = $state<DiagnosisReport | null>(null);
  let btDiag = $state<DiagnosisReport | null>(null);
  let kbdLeds = $state<[string, number, number][]>([]);
  let wifiProbe = $state<WifiProbeReport | null>(null);
  let probeBusy = $state(false);

  let fpLog = $state("");
  let actionMsg = $state("");
  let probeMsg = $state("");
  let wifiApplyMsg = $state("");
  let pendingWifi = $state<RepairStrategy | null>(null);
  let gpuApplyMsg = $state("");
  let pendingGpu = $state<RepairStrategy | null>(null);

  let {
    focus = null,
  }: {
    focus?: HardwareCategory | null;
  } = $props();

  onMount(async () => {
    await refreshAll();
    if (focus) {
      const target = document.getElementById(`card-${focus}`);
      target?.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  });

  async function refreshAll() {
    const [p, fp, face, wifi, bt, leds, gpu] = await Promise.all([
      api.getPrivacyScreenStatus(),
      api.diagnoseCategory({ category: "fingerprint" }),
      api.diagnoseCategory({ category: "facial_recognition" }),
      api.diagnoseCategory({ category: "wifi" }),
      api.diagnoseCategory({ category: "bluetooth" }),
      api.listKeyboardLeds(),
      api.diagnoseCategory({ category: "graphics" }),
    ]);
    privacy = p;
    fpDiag = fp;
    faceDiag = face;
    wifiDiag = wifi;
    btDiag = bt;
    gpuDiag = gpu;
    kbdLeds = leds as [string, number, number][];
  }

  async function togglePrivacy(enable: boolean) {
    try {
      privacy = await api.togglePrivacyScreen(enable);
      actionMsg = `Privacy screen set to ${enable ? 'ON' : 'OFF'}`;
    } catch (e) {
      actionMsg = String(e);
    }
  }

  async function enrollFinger() {
    fpLog = "Touch reader with your right index finger repeatedly...";
    try {
      fpLog = await api.fingerprintEnrollStep("right-index-finger");
    } catch (e) {
      fpLog = String(e);
    }
  }

  async function verifyFinger() {
    fpLog = "Touch sensor to verify fingerprint...";
    try {
      fpLog = await api.fingerprintVerifyStep();
    } catch (e) {
      fpLog = String(e);
    }
  }

  async function setKbdBrightness(name: string, val: number) {
    try {
      await api.setKeyboardLedBrightness(name, val);
      kbdLeds = (await api.listKeyboardLeds()) as [string, number, number][];
    } catch (e) {
      actionMsg = String(e);
    }
  }

  async function runWifiProbe() {
    probeBusy = true;
    probeMsg = "";
    try {
      wifiProbe = await api.wifiHealthReport(true);
      wifiDiag = await api.diagnoseCategory({ category: "wifi" });
    } catch (e) {
      probeMsg = String(e);
    } finally {
      probeBusy = false;
    }
  }

  async function applyWifiStrategy(strat: RepairStrategy) {
    // `window.confirm` never renders inside the Tauri webview and answers
    // "cancelled", so higher-risk strategies open an in-page confirmation
    // instead of silently doing nothing.
    if (strat.risk !== "low") {
      pendingWifi = strat;
      return;
    }
    await runWifiStrategy(strat);
  }

  async function runWifiStrategy(strat: RepairStrategy) {
    pendingWifi = null;
    wifiApplyMsg = "Applying Wi-Fi repair through the privileged helper...";
    try {
      const res = await api.applyRepairStrategy("wifi", strat);
      wifiApplyMsg = res.message;
      wifiDiag = await api.diagnoseCategory({ category: "wifi" });
    } catch (e) {
      wifiApplyMsg = String(e);
    }
  }

  async function applyGpuStrategy(strat: RepairStrategy) {
    // Same in-page confirmation rule as Wi-Fi: no script dialogs in Tauri.
    // GPU driver changes are medium/sensitive risk and reboot-gated, so they
    // always confirm explicitly here.
    if (strat.risk !== "low") {
      pendingGpu = strat;
      return;
    }
    await runGpuStrategy(strat);
  }

  async function runGpuStrategy(strat: RepairStrategy) {
    pendingGpu = null;
    gpuApplyMsg = strat.requires_reboot_for_full_effect
      ? "Applying graphics repair through the privileged helper. This change takes effect after a reboot."
      : "Applying graphics repair through the privileged helper...";
    try {
      const res = await api.applyRepairStrategy("graphics", strat);
      gpuApplyMsg = res.message;
      gpuDiag = await api.diagnoseCategory({ category: "graphics" });
    } catch (e) {
      gpuApplyMsg = String(e);
    }
  }

  function verdictBadge(verdict: string) {
    if (verdict === "healthy") return "badge-ok";
    if (verdict === "degraded") return "badge-danger";
    return "badge-warn";
  }

  function signed(value: number | null, unit: string) {
    if (value === null) return "—";
    return `${value > 0 ? "+" : ""}${value.toFixed(1)} ${unit}`;
  }
</script>

<div class="page-container">
  <!-- Header -->
  <div class="card">
    <div class="row-between">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <Icon name="shield" size={20} />
          <h2>Hardware Privacy, Biometrics & Peripherals</h2>
        </div>
        <p class="subtext">
          Kernel DRM privacy controls, fingerprint driver compatibility, V4L2 camera streams, keyboard lighting, wireless connectivity, and GPU driver binding for this machine.
        </p>
      </div>

      <button class="btn btn-sm" onclick={refreshAll}>
        <Icon name="refresh" size={12} />
        Refresh Hardware
      </button>
    </div>
  </div>

  {#if actionMsg}
    <div class="banner banner-warning">
      <div class="row">
        <Icon name="alert" size={16} />
        <span>{actionMsg}</span>
      </div>
    </div>
  {/if}

  <div class="grid-2">
    <!-- Privacy Screen Card -->
    <div class="card col" id="card-privacy_screen" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="shield" size={18} />
          <strong>Hardware Privacy Screen</strong>
        </div>
        <span class="badge {privacy?.supported_by_drm ? 'badge-ok' : 'badge-warn'}">
          {privacy?.supported_by_drm ? 'DRM Supported' : 'No DRM Interface'}
        </span>
      </div>

      <p class="subtext">
        {privacy?.explanation}
      </p>

      {#if privacy?.supported_by_drm}
        <div class="row" style="gap: 8px;">
          <button class="btn btn-primary" onclick={() => togglePrivacy(true)}>
            Enable Hardware Privacy
          </button>
          <button class="btn" onclick={() => togglePrivacy(false)}>
            Disable Privacy
          </button>
        </div>
      {:else}
        <div class="card-inset subtext" style="font-size: 12px;">
          <strong>Authenticity Guardrail:</strong> KernelBridge never fakes hardware privacy screens with ordinary backlight dimming. If DRM `privacy_screen_sw_state` is missing on your kernel, the software toggle stays disabled until upstream drivers bridge it.
        </div>
      {/if}
    </div>

    <!-- Fingerprint Reader Card -->
    <div class="card col" id="card-fingerprint" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="fingerprint" size={18} />
          <strong>Fingerprint Sensor</strong>
        </div>
        <span class="badge {fpDiag?.healthy ? 'badge-ok' : 'badge-warn'}">
          {fpDiag?.healthy ? 'fprintd available' : 'Driver or service missing'}
        </span>
      </div>

      <p class="subtext">
        {fpDiag?.problem_summary}
      </p>

      {#if fpDiag?.hardware_gap_explanation}
        <div class="card-inset subtext" style="font-size: 12px;">
          {fpDiag.hardware_gap_explanation}
        </div>
      {/if}

      <div class="row" style="gap: 8px;">
        <button class="btn btn-primary btn-sm" onclick={enrollFinger}>
          Enroll Fingerprint
        </button>
        <button class="btn btn-sm" onclick={verifyFinger}>
          Verify Test
        </button>
      </div>

      {#if fpLog}
        <div class="card-inset mono subtext" style="font-size: 11.5px;">
          {fpLog}
        </div>
      {/if}
    </div>

    <!-- Camera & Facial Auth Card -->
    <div class="card col" id="card-facial_recognition" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="camera" size={18} />
          <strong>Webcam & Facial Recognition</strong>
        </div>
        <span class="badge {faceDiag?.healthy ? 'badge-ok' : 'badge-warn'}">
          {faceDiag?.healthy ? 'IR sensor detected' : 'No usable IR sensor'}
        </span>
      </div>

      <p class="subtext">
        {faceDiag?.problem_summary}
      </p>

      {#if faceDiag?.hardware_gap_explanation}
        <div class="card-inset subtext" style="font-size: 12px;">
          {faceDiag.hardware_gap_explanation}
        </div>
      {/if}
    </div>

    <!-- Connectivity (Wi-Fi & Bluetooth) -->
    <div class="card col" id="card-wifi" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="wifi" size={18} />
          <strong>Wireless Radios (Wi-Fi & Bluetooth)</strong>
        </div>
        <span class="badge {(wifiDiag?.healthy && btDiag?.healthy) ? 'badge-ok' : 'badge-warn'}">
          {(wifiDiag?.healthy && btDiag?.healthy) ? 'No radio fault detected' : 'Needs check'}
        </span>
      </div>

      <div class="col" style="gap: 6px;">
        <div class="card-inset row-between">
          <div class="row" style="gap: 8px;">
            <Icon name="wifi" size={16} />
            <span>Wi-Fi Status:</span>
          </div>
          <strong>{wifiDiag?.problem_summary}</strong>
        </div>

        <div class="card-inset row-between">
          <div class="row" style="gap: 8px;">
            <Icon name="bluetooth" size={16} />
            <span>Bluetooth Status:</span>
          </div>
          <strong>{btDiag?.problem_summary}</strong>
        </div>
      </div>
    </div>
  </div>

  <!-- Wi-Fi Link Health & Kernel Comparison -->
  <div class="card col" style="gap: 12px;">
    <div class="row-between">
      <div class="row" style="gap: 8px;">
        <Icon name="wifi" size={18} />
        <strong>Wi-Fi Link Health & Kernel Comparison</strong>
      </div>
      <div class="row" style="gap: 8px;">
        {#if wifiProbe}
          <span class="badge {verdictBadge(wifiProbe.snapshot.verdict)}">
            {wifiProbe.snapshot.verdict}
          </span>
        {/if}
        <button class="btn btn-primary btn-sm" onclick={runWifiProbe} disabled={probeBusy}>
          {probeBusy ? "Probing link…" : "Run Link Probe"}
        </button>
      </div>
    </div>

    <p class="subtext">
      Measures the live link (signal, negotiated rates, retry and beacon counters, driver-log
      errors) and compares it with the last probe taken on a different kernel. The deep probe adds
      a 2-second counter window and four ICMP pings to your local gateway — never an internet speed
      test. Signal strength alone is never treated as proof of a kernel regression.
    </p>

    {#if probeMsg}
      <div class="banner banner-warning">
        <div class="row">
          <Icon name="alert" size={16} />
          <span>{probeMsg}</span>
        </div>
      </div>
    {/if}

    {#if wifiProbe}
      <div class="card-inset subtext" style="font-size: 12.5px;">
        {wifiProbe.snapshot.summary}
      </div>

      <div class="grid-2" style="gap: 8px;">
        <div class="card-inset col" style="gap: 2px;">
          <span class="subtext">Signal / band</span>
          <strong>
            {wifiProbe.snapshot.signal_dbm ?? "—"} dBm
            {wifiProbe.snapshot.band ? `· ${wifiProbe.snapshot.band}` : ""}
          </strong>
        </div>
        <div class="card-inset col" style="gap: 2px;">
          <span class="subtext">Negotiated TX / RX</span>
          <strong>
            {wifiProbe.snapshot.tx_bitrate_mbps ?? "—"} / {wifiProbe.snapshot.rx_bitrate_mbps ?? "—"} Mbit/s
          </strong>
        </div>
        <div class="card-inset col" style="gap: 2px;">
          <span class="subtext">TX retry ratio (probe window)</span>
          <strong>
            {wifiProbe.snapshot.retry_ratio_pct !== null
              ? `${wifiProbe.snapshot.retry_ratio_pct.toFixed(1)} %`
              : "no traffic in window"}
          </strong>
        </div>
        <div class="card-inset col" style="gap: 2px;">
          <span class="subtext">Gateway ping</span>
          <strong>
            {wifiProbe.details.ping?.avg_ms !== null && wifiProbe.details.ping?.avg_ms !== undefined
              ? `${wifiProbe.details.ping.avg_ms.toFixed(1)} ms avg · ${wifiProbe.details.ping.loss_pct.toFixed(0)} % loss`
              : "not measured"}
          </strong>
        </div>
      </div>

      <div class="mono subtext" style="font-size: 11.5px;">
        interface {wifiProbe.details.interface} · driver {wifiProbe.details.driver}
        {wifiProbe.details.firmware_version ? ` · firmware ${wifiProbe.details.firmware_version}` : ""}
        · kernel {wifiProbe.snapshot.kernel_release}
        {wifiProbe.details.gateway ? ` · gateway ${wifiProbe.details.gateway}` : ""}
        · score {wifiProbe.snapshot.health_score}/100
      </div>

      {#if wifiProbe.details.error_signatures.length > 0}
        <div class="card-inset col" style="gap: 4px;">
          <strong>Kernel-log driver errors (last 6 hours)</strong>
          <span class="subtext">
            {wifiProbe.snapshot.driver_error_count} matching line(s):
            {wifiProbe.details.error_signatures.join(", ")}
          </span>
        </div>
      {:else if !wifiProbe.details.kernel_log_available}
        <div class="card-inset subtext">
          Kernel log is not readable by your user (journalctl permission or kernel.dmesg_restrict).
          Driver-error evidence is therefore absent, not proven clean.
        </div>
      {/if}

      <div class="card-inset col" style="gap: 6px;">
        <div class="row-between">
          <strong>Cross-kernel comparison</strong>
          <span class="badge {verdictBadge(wifiProbe.comparison.verdict)}">
            {wifiProbe.comparison.verdict.replaceAll("_", " ")}
          </span>
        </div>
        <span class="subtext">{wifiProbe.comparison.summary}</span>
        {#if wifiProbe.comparison.has_baseline}
          <div class="row" style="gap: 6px; flex-wrap: wrap;">
            <span class="badge">signal {signed(wifiProbe.comparison.signal_delta_db, "dB")}</span>
            <span class="badge">retry {signed(wifiProbe.comparison.retry_ratio_delta_pct, "pts")}</span>
            <span class="badge">latency {signed(wifiProbe.comparison.ping_avg_delta_ms, "ms")}</span>
            <span class="badge">loss {signed(wifiProbe.comparison.ping_loss_delta_pct, "pts")}</span>
            <span class="badge">beacon {signed(wifiProbe.comparison.beacon_loss_rate_delta_per_min, "/min")}</span>
            <span class="badge">
              driver errors {wifiProbe.comparison.driver_error_delta !== null
                ? `${wifiProbe.comparison.driver_error_delta > 0 ? "+" : ""}${wifiProbe.comparison.driver_error_delta}`
                : "—"}
            </span>
          </div>
        {/if}
      </div>

      {#if wifiProbe.details.candidates.length > 1}
        <div class="col" style="gap: 4px;">
          <strong>Detected Wi-Fi interfaces</strong>
          {#each wifiProbe.details.candidates as candidate}
            <div class="card-inset row-between">
              <span class="mono">{candidate.name} · {candidate.driver}</span>
              <span class="subtext">
                {candidate.connected ? "connected" : "not associated"}
                {candidate.signal_dbm !== null ? ` · ${candidate.signal_dbm} dBm` : ""}
                {candidate.band ? ` · ${candidate.band}` : ""}
              </span>
            </div>
          {/each}
        </div>
      {/if}
    {:else}
      <div class="card-inset subtext">
        No probe recorded in this session. Run a probe while connected, then repeat it after
        booting the previous kernel to build an A/B comparison.
      </div>
    {/if}

    {#if wifiDiag?.hardware_gap_explanation}
      <div class="banner banner-warning">
        <div class="row">
          <Icon name="alert" size={16} />
          <span>{wifiDiag.hardware_gap_explanation}</span>
        </div>
      </div>
    {/if}

    {#if wifiDiag && wifiDiag.strategies.length > 0}
      <div class="col" style="gap: 8px;">
        <strong>Available Wi-Fi repairs</strong>
        {#each wifiDiag.strategies as strat}
          <div class="card-inset row-between">
            <div class="col" style="gap: 2px;">
              <span><strong>{strat.title}</strong></span>
              <span class="subtext">{strat.explanation}</span>
              <span class="subtext" style="font-size: 11.5px;">Verify: {strat.verification_hint}</span>
            </div>
            {#if pendingWifi?.id === strat.id}
              <div class="row" style="gap: 6px;">
                <button class="btn btn-primary btn-sm" onclick={() => runWifiStrategy(strat)}>
                  Confirm & apply
                </button>
                <button class="btn btn-sm" onclick={() => (pendingWifi = null)}>Cancel</button>
              </div>
            {:else}
              <button class="btn btn-sm" onclick={() => applyWifiStrategy(strat)}>
                Apply
              </button>
            {/if}
          </div>
          {#if pendingWifi?.id === strat.id}
            <div class="banner banner-warning">
              <div class="row">
                <Icon name="alert" size={16} />
                <span>
                  This is a {strat.risk.replace("_", " ")} risk change. It is backed up and reversible,
                  but it rewrites driver or network configuration and may interrupt connectivity.
                </span>
              </div>
            </div>
          {/if}
        {/each}
      </div>
    {/if}

    {#if wifiApplyMsg}
      <div class="card-inset mono subtext" style="font-size: 11.5px;">
        {wifiApplyMsg}
      </div>
    {/if}
  </div>

  <!-- Graphics / GPU Driver -->
  <div class="card col" id="card-graphics" style="gap: 12px;">
    <div class="row-between">
      <div class="row" style="gap: 8px;">
        <Icon name="gpu" size={18} />
        <strong>Graphics & GPU Driver</strong>
      </div>
      <span class="badge {gpuDiag?.healthy ? 'badge-ok' : 'badge-warn'}">
        {gpuDiag?.healthy ? 'GPU operational' : 'Needs check'}
      </span>
    </div>

    <p class="subtext">
      Enumerates every display device from the kernel, checks which driver owns it
      (NVIDIA proprietary vs nouveau, AMD amdgpu vs radeon, Intel i915/xe), and verifies
      rendering functionally. Driver changes are never live-reloaded — they apply at reboot.
    </p>

    {#if gpuDiag}
      <div class="card-inset col" style="gap: 2px;">
        <strong>{gpuDiag.problem_summary}</strong>
        <span class="subtext">Likely cause: {gpuDiag.root_cause}</span>
      </div>

      <div class="col" style="gap: 4px;">
        {#each gpuDiag.steps as step, stepIndex (step.layer + ":" + stepIndex)}
          <div class="card-inset col" style="gap: 2px;">
            <div class="row-between">
              <strong style="font-size: 12.5px;">{step.layer}</strong>
              <span class="badge {step.status === 'ok' ? 'badge-ok' : step.status === 'failed' ? 'badge-danger' : 'badge-warn'}">
                {step.status}
              </span>
            </div>
            <span style="font-size: 12.5px;">{step.summary}</span>
            <span class="mono subtext" style="font-size: 11px;">{step.evidence}</span>
          </div>
        {/each}
      </div>

      {#if gpuDiag.hardware_gap_explanation}
        <div class="banner banner-warning">
          <div class="row">
            <Icon name="alert" size={16} />
            <span>{gpuDiag.hardware_gap_explanation}</span>
          </div>
        </div>
      {/if}

      {#if gpuDiag.strategies.length > 0}
        <div class="col" style="gap: 8px;">
          <strong>Available GPU repairs</strong>
          {#each gpuDiag.strategies as strat}
            <div class="card-inset row-between">
              <div class="col" style="gap: 2px;">
                <span><strong>{strat.title}</strong></span>
                <span class="subtext">{strat.explanation}</span>
                <span class="subtext" style="font-size: 11.5px;">Verify: {strat.verification_hint}</span>
              </div>
              {#if pendingGpu?.id === strat.id}
                <div class="row" style="gap: 6px;">
                  <button class="btn btn-primary btn-sm" onclick={() => runGpuStrategy(strat)}>
                    Confirm & apply
                  </button>
                  <button class="btn btn-sm" onclick={() => (pendingGpu = null)}>Cancel</button>
                </div>
              {:else}
                <button class="btn btn-sm" onclick={() => applyGpuStrategy(strat)}>
                  Apply
                </button>
              {/if}
            </div>
            {#if pendingGpu?.id === strat.id}
              <div class="banner banner-warning">
                <div class="row">
                  <Icon name="alert" size={16} />
                  <span>
                    This is a {strat.risk.replace("_", " ")} risk change.
                    {#if strat.requires_reboot_for_full_effect}
                      It takes effect after a reboot — close your work first.
                    {/if}
                    It is backed up and reversible from Recovery Center.
                  </span>
                </div>
              </div>
            {/if}
          {/each}
        </div>
      {/if}

      {#if gpuApplyMsg}
        <div class="card-inset mono subtext" style="font-size: 11.5px;">
          {gpuApplyMsg}
        </div>
      {/if}
    {:else}
      <div class="card-inset subtext">Inspecting graphics devices…</div>
    {/if}
  </div>

  <!-- Keyboard Backlight LEDs -->
  {#if kbdLeds.length > 0}
    <div class="card col" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="keyboard" size={18} />
          <strong>Keyboard Backlight Brightness</strong>
        </div>
      </div>

      <div class="grid-2">
        {#each kbdLeds as [name, brightness, maxB]}
          <div class="card-inset row-between">
            <div class="col" style="gap: 2px;">
              <strong>{name}</strong>
              <span class="subtext">Level: {brightness} / {maxB}</span>
            </div>

            <div class="row" style="gap: 6px;">
              <button class="btn btn-sm" onclick={() => setKbdBrightness(name, 0)}>Off (0)</button>
              <button class="btn btn-sm" onclick={() => setKbdBrightness(name, Math.round(maxB / 2))}>Medium</button>
              <button class="btn btn-primary btn-sm" onclick={() => setKbdBrightness(name, maxB)}>Max ({maxB})</button>
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/if}
</div>
