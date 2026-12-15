<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type { AutomatedScanReport, DiagnosisReport, HardwareCategory, MachineProfile } from "../lib/types";
  import Icon from "./Icon.svelte";

  let {
    profile,
    onNavigate,
    onStartTroubleshooting,
  }: {
    profile: MachineProfile | null;
    onNavigate: (view: string) => void;
    onStartTroubleshooting: (category: HardwareCategory) => void;
  } = $props();

  let scanning = $state(false);
  let scanReport = $state<AutomatedScanReport | null>(null);
  let scanError = $state("");

  onMount(async () => {
    runScan();
  });

  async function runScan() {
    scanning = true;
    scanError = "";
    try {
      scanReport = await api.runAutomatedScan();
    } catch (e) {
      scanError = String(e);
    } finally {
      scanning = false;
    }
  }

  const components: {
    id: HardwareCategory;
    name: string;
    icon: string;
    view: string;
    description: string;
  }[] = [
    {
      id: "special_keys",
      name: "Special Keys & Buttons",
      icon: "keyboard",
      view: "special_keys",
      description: "Side volume, F-keys, privacy button, calendar & call controls",
    },
    {
      id: "microphone",
      name: "Microphone & Audio Input",
      icon: "mic",
      view: "audio",
      description: "ALSA capture channels, PipeWire input routing & codec quirks",
    },
    {
      id: "speakers",
      name: "Speakers & Playback",
      icon: "speaker",
      view: "audio",
      description: "Analog stereo playback, headphone jack sensing & volume controls",
    },
    {
      id: "privacy_screen",
      name: "Privacy Screen",
      icon: "shield",
      view: "hardware",
      description: "Kernel DRM privacy controls and honest capability reporting",
    },
    {
      id: "fingerprint",
      name: "Fingerprint Reader",
      icon: "fingerprint",
      view: "hardware",
      description: "Sensor identification, libfprint compatibility & PAM authentication",
    },
    {
      id: "facial_recognition",
      name: "Camera & Face Recognition",
      icon: "camera",
      view: "hardware",
      description: "Infrared V4L2 camera stream detection & local Howdy authentication",
    },
    {
      id: "wifi",
      name: "Wi-Fi Link Health",
      icon: "wifi",
      view: "hardware",
      description: "Link quality probing, driver power saving & kernel-regression checks",
    },
    {
      id: "keyboard_backlight",
      name: "Backlight & Power",
      icon: "battery",
      view: "hardware",
      description: "Keyboard LED brightness and suspend (mem_sleep) firmware state",
    },
  ];

  function diagnosticFor(cat: HardwareCategory): DiagnosisReport | undefined {
    return scanReport?.diagnostics.find((d) => d.category === cat);
  }

  function componentState(cat: HardwareCategory): {
    label: string;
    badge: "badge-ok" | "badge-warn" | "badge-danger" | "";
  } {
    if (scanError) return { label: "Scan failed", badge: "badge-danger" };
    if (!scanReport) return { label: "Not checked yet", badge: "" };
    const report = diagnosticFor(cat);
    if (!report) return { label: "Not scanned", badge: "" };
    if (report.strategies.length > 0) return { label: "Repair available", badge: "badge-warn" };
    if (report.hardware_gap_explanation) return { label: "Unsupported", badge: "badge-warn" };
    if (report.healthy) return { label: "Healthy", badge: "badge-ok" };
    return { label: "Issue detected", badge: "badge-warn" };
  }

  // Only reports with at least one typed strategy are actionable repairs.
  // Everything else is either healthy, a hardware limitation, or unverified.
  function actionableRepairs(): DiagnosisReport[] {
    if (!scanReport) return [];
    return scanReport.diagnostics.filter((d) => d.strategies.length > 0);
  }

  function hardwareGaps(): DiagnosisReport[] {
    if (!scanReport) return [];
    return scanReport.diagnostics.filter((d) => d.hardware_gap_explanation);
  }

  function healthyCount(): number {
    if (!scanReport) return 0;
    return scanReport.diagnostics.filter((d) => d.healthy).length;
  }
</script>

<div class="page-container">
  <!-- System Status Header Card -->
  <div class="card">
    <div class="row-between" style="align-items: flex-start;">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <h2>Hardware Health Overview</h2>
          {#if scanning}
            <span class="badge badge-primary">
              <Icon name="refresh" size={12} class="spin" />
              Scanning System...
            </span>
          {:else if scanError}
            <span class="badge badge-danger">
              <Icon name="warn" size={12} />
              Scan Failed
            </span>
          {:else if actionableRepairs().length > 0}
            <span class="badge badge-warn">
              <Icon name="alert" size={12} />
              {actionableRepairs().length} Repairable Subsystem{actionableRepairs().length === 1 ? "" : "s"}
            </span>
          {:else if scanReport}
            <span class="badge badge-ok">
              <Icon name="check" size={12} />
              No faults found in {scanReport.diagnostics.length} checked subsystem{scanReport.diagnostics.length === 1 ? "" : "s"}
            </span>
          {/if}
        </div>
        <p class="subtext">
          {#if profile}
            Detected <strong>{profile.manufacturer} {profile.model}</strong> running Linux <strong>{profile.kernel_release}</strong> on {profile.distro_name}.
            {#if scanReport}
              {healthyCount()} of {scanReport.diagnostics.length} checked subsystem{scanReport.diagnostics.length === 1 ? "" : "s"} reported healthy.
            {/if}
          {:else}
            Scanning Linux kernel, drivers, ACPI/WMI interfaces, and sound servers...
          {/if}
        </p>
      </div>

      <div class="row" style="gap: 8px;">
        <button class="btn" disabled={scanning} onclick={runScan}>
          <Icon name="refresh" size={14} />
          Rescan Hardware
        </button>
        <button
          class="btn btn-primary"
          onclick={() => onNavigate("smart_repair")}
        >
          <Icon name="sparkles" size={14} />
          Smart Repair
        </button>
      </div>
    </div>

    {#if scanError}
      <div class="banner banner-danger" style="margin-top: 14px;">
        <div class="row">
          <Icon name="alert" size={18} />
          <span>Scan failed: {scanError} — subsystem states below are unknown, not healthy.</span>
        </div>
      </div>
    {/if}
  </div>

  <!-- Actionable repairs: only reports that actually carry typed strategies -->
  {#if scanReport && actionableRepairs().length > 0}
    <div class="card" style="border-left: 4px solid var(--accent-warning);">
      <div class="row-between" style="margin-bottom: 12px;">
        <div>
          <h3 style="color: var(--accent-warning-bright);">Repairable Subsystems</h3>
          <p class="subtext">These diagnostics produced ranked, evidence-backed repair candidates:</p>
        </div>
      </div>

      <div class="col" style="gap: 10px;">
        {#each actionableRepairs() as issue}
          <div class="card-inset row-between">
            <div class="col" style="gap: 3px; flex: 1;">
              <div class="row" style="gap: 8px;">
                <strong>{issue.category.replace('_', ' ').toUpperCase()}</strong>
                <span class="badge {issue.healthy ? 'badge-ok' : 'badge-warn'}">
                  {issue.strategies.length} repair candidate{issue.strategies.length === 1 ? "" : "s"}
                </span>
              </div>
              <div class="subtext">{issue.problem_summary}</div>
            </div>

            <div class="row" style="gap: 8px;">
              <button
                class="btn btn-primary btn-sm"
                onclick={() => onStartTroubleshooting(issue.category)}
              >
                <Icon name="wrench" size={13} />
                Repair This
              </button>
            </div>
          </div>
        {/each}
      </div>
    </div>
  {/if}

  <!-- Hardware limitations: honest gaps, not repairs -->
  {#if scanReport && hardwareGaps().length > 0}
    <div class="card col" style="gap: 8px; border-left: 4px solid var(--border-strong);">
      <div class="row" style="gap: 8px;">
        <Icon name="info" size={16} />
        <strong>Hardware limitations (software cannot fix these)</strong>
      </div>
      {#each hardwareGaps() as gap}
        <div class="card-inset col" style="gap: 2px;">
          <span class="mono subtext" style="font-size: 10.5px;">{gap.category.replace(/_/g, " ").toUpperCase()}</span>
          <span class="subtext">{gap.hardware_gap_explanation}</span>
        </div>
      {/each}
    </div>
  {/if}

  <!-- Hardware Component Grid -->
  <div>
    <div class="row-between" style="margin-bottom: 12px;">
      <div>
        <h3>Hardware Subsystems</h3>
        <p class="subtext">Statuses come from the last scan only — absence of a fault report never implies a device was checked.</p>
      </div>
    </div>

    <div class="grid-4">
      {#each components as comp}
        {@const state = componentState(comp.id)}
        <div
          class="card card-interactive col"
          style="gap: 12px; justify-content: space-between;"
          onclick={() => onNavigate(comp.view)}
          role="button"
          tabindex="0"
          onkeydown={(e) => e.key === "Enter" && onNavigate(comp.view)}
        >
          <div class="col" style="gap: 8px;">
            <div class="row-between">
              <div class="brand-logo" style="width: 32px; height: 32px; background: var(--bg-inset); border: 1px solid var(--border);">
                <Icon name={comp.icon} size={16} />
              </div>

              {#if state.badge}
                <span class="badge {state.badge}">
                  {#if state.badge === "badge-ok"}<Icon name="check" size={10} />
                  {:else if state.badge === "badge-danger"}<Icon name="warn" size={10} />
                  {:else}<Icon name="alert" size={10} />
                  {/if}
                  {state.label}
                </span>
              {:else}
                <span class="badge">{state.label}</span>
              {/if}
            </div>

            <div>
              <strong>{comp.name}</strong>
              <p class="subtext" style="font-size: 12px; margin-top: 3px;">
                {comp.description}
              </p>
            </div>
          </div>

          <div class="row-between" style="border-top: 1px solid var(--border-muted); padding-top: 10px;">
            <span class="subtext" style="font-size: 11.5px;">Inspect & Configure</span>
            <Icon name="chevron-right" size={14} />
          </div>
        </div>
      {/each}
    </div>
  </div>

  <!-- Hardware Architecture Footer -->
  <div class="card col" style="gap: 8px; font-size: 12px;">
    <div class="row" style="gap: 6px;">
      <Icon name="terminal" size={14} />
      <strong>Machine-aware repairs:</strong>
    </div>
    <div class="subtext">
      KernelBridge profiles each laptop at runtime and only offers repairs whose hardware and software requirements match. Vendor-specific recipes are scoped by manufacturer, model, codec, USB ID, or kernel interface; testing one reference machine never marks another model as supported.
    </div>
  </div>
</div>

<style>
  :global(.spin) {
    animation: kb-spin 1s linear infinite;
  }
  @keyframes kb-spin {
    from { transform: rotate(0deg); }
    to { transform: rotate(360deg); }
  }
</style>
