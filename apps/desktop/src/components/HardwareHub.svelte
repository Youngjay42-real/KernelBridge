<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    DiagnosisReport,
    PrivacyScreenStatus,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  let privacy = $state<PrivacyScreenStatus | null>(null);
  let fpDiag = $state<DiagnosisReport | null>(null);
  let faceDiag = $state<DiagnosisReport | null>(null);
  let wifiDiag = $state<DiagnosisReport | null>(null);
  let btDiag = $state<DiagnosisReport | null>(null);
  let kbdLeds = $state<[string, number, number][]>([]);

  let fpLog = $state("");
  let actionMsg = $state("");

  onMount(async () => {
    await refreshAll();
  });

  async function refreshAll() {
    const [p, fp, face, wifi, bt, leds] = await Promise.all([
      api.getPrivacyScreenStatus(),
      api.diagnoseCategory({ category: "fingerprint" }),
      api.diagnoseCategory({ category: "facial_recognition" }),
      api.diagnoseCategory({ category: "wifi" }),
      api.diagnoseCategory({ category: "bluetooth" }),
      api.listKeyboardLeds(),
    ]);
    privacy = p;
    fpDiag = fp;
    faceDiag = face;
    wifiDiag = wifi;
    btDiag = bt;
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
          Kernel DRM privacy controls, fingerprint driver compatibility, V4L2 camera streams, keyboard lighting, and wireless connectivity for this machine.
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
    <div class="card col" style="gap: 12px;">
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
    <div class="card col" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="fingerprint" size={18} />
          <strong>Fingerprint Sensor</strong>
        </div>
        <span class="badge {fpDiag?.healthy ? 'badge-ok' : 'badge-warn'}">
          {fpDiag?.healthy ? 'fprintd Ready' : 'Special Driver Needed'}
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
    <div class="card col" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="camera" size={18} />
          <strong>Webcam & Facial Recognition</strong>
        </div>
        <span class="badge {faceDiag?.healthy ? 'badge-ok' : 'badge-warn'}">
          {faceDiag?.healthy ? 'IR Stream Verified' : 'Check Sensor'}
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
    <div class="card col" style="gap: 12px;">
      <div class="row-between">
        <div class="row" style="gap: 8px;">
          <Icon name="wifi" size={18} />
          <strong>Wireless Radios (Wi-Fi & Bluetooth)</strong>
        </div>
        <span class="badge {(wifiDiag?.healthy && btDiag?.healthy) ? 'badge-ok' : 'badge-warn'}">
          {(wifiDiag?.healthy && btDiag?.healthy) ? 'Unblocked' : 'Needs Check'}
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
