<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    AutomatedScanReport,
    DiagnosisReport,
    HardwareCategory,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  let {
    initialCategory = null,
    onNavigate,
    onReview,
  }: {
    initialCategory?: HardwareCategory | null;
    onNavigate: (view: string) => void;
    onReview?: (category: HardwareCategory) => void;
  } = $props();

  let report = $state<AutomatedScanReport | null>(null);
  let scanning = $state(true);
  let scanError = $state("");
  let search = $state("");
  let stateFilter = $state<"all" | "healthy" | "issue" | "repair" | "unsupported">("all");

  const labels: Record<string, { title: string; icon: string }> = {
    special_keys: { title: "Special Keys & Buttons", icon: "keyboard" },
    microphone: { title: "Microphone & Capture", icon: "mic" },
    speakers: { title: "Speakers & Playback", icon: "speaker" },
    headphones: { title: "Headphone Jack", icon: "headphones" },
    privacy_screen: { title: "Privacy Screen", icon: "shield" },
    fingerprint: { title: "Fingerprint Reader", icon: "fingerprint" },
    facial_recognition: { title: "Camera & Face Recognition", icon: "camera" },
    wifi: { title: "Wi-Fi", icon: "wifi" },
    bluetooth: { title: "Bluetooth", icon: "bluetooth" },
    keyboard_backlight: { title: "Keyboard Backlight", icon: "battery" },
    power_suspend: { title: "Suspend & Power", icon: "moon" },
    screen_rotation: { title: "Screen Rotation", icon: "overview" },
    tablet_mode: { title: "Tablet Mode", icon: "overview" },
    touchscreen: { title: "Touchscreen", icon: "overview" },
    touchpad: { title: "Touchpad", icon: "overview" },
    external_display: { title: "External Display", icon: "overview" },
    webcam: { title: "Webcam", icon: "camera" },
    graphics: { title: "Graphics & GPU Driver", icon: "gpu" },
    usb_dock: { title: "USB & Dock", icon: "terminal" },
  };

  onMount(async () => {
    await scan();
  });

  async function scan() {
    scanning = true;
    scanError = "";
    try {
      report = await api.runAutomatedScan();
      if (initialCategory) {
        stateFilter = "all";
        search = "";
      }
    } catch (e) {
      scanError = String(e);
    } finally {
      scanning = false;
    }
  }

  type State = "healthy" | "issue" | "repair" | "unsupported" | "unknown";

  function stateOf(d: DiagnosisReport): State {
    if (d.strategies.length > 0) return "repair";
    if (d.hardware_gap_explanation) return "unsupported";
    if (d.healthy) return "healthy";
    return "issue";
  }

  const stateMeta: Record<State, { label: string; badge: string; icon: string }> = {
    healthy: { label: "Healthy", badge: "badge-ok", icon: "check" },
    issue: { label: "Issue detected", badge: "badge-warn", icon: "alert" },
    repair: { label: "Repair available", badge: "badge-warn", icon: "wrench" },
    unsupported: { label: "Unsupported by hardware", badge: "", icon: "info" },
    unknown: { label: "Unknown", badge: "", icon: "info" },
  };

  function labelFor(d: DiagnosisReport) {
    return labels[d.category] ?? { title: d.category.replace(/_/g, " "), icon: "overview" };
  }

  /// "Review in Smart Repair" must land on that subsystem's candidates, not on
  /// an undifferentiated plan, otherwise the click looks like it did nothing.
  function reviewInSmartRepair(category: HardwareCategory) {
    if (onReview) onReview(category);
    else onNavigate("smart_repair");
  }

  function visible(): DiagnosisReport[] {
    if (!report) return [];
    const q = search.trim().toLowerCase();
    return report.diagnostics.filter((d) => {
      if (stateFilter !== "all" && stateOf(d) !== stateFilter) return false;
      if (!q) return true;
      const haystack = [
        d.category,
        d.problem_summary,
        d.root_cause,
        ...d.steps.map((s) => `${s.layer} ${s.summary} ${s.evidence}`),
      ]
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
  }

  function counts() {
    const all = report?.diagnostics ?? [];
    return {
      total: all.length,
      healthy: all.filter((d) => stateOf(d) === "healthy").length,
      issue: all.filter((d) => stateOf(d) === "issue").length,
      repair: all.filter((d) => stateOf(d) === "repair").length,
      unsupported: all.filter((d) => stateOf(d) === "unsupported").length,
    };
  }

  function statusBadge(status: string) {
    if (status === "ok") return "badge-ok";
    if (status === "failed") return "badge-danger";
    if (status === "unsupported") return "";
    return "badge-warn";
  }
</script>

<div class="page-container">
  <div class="card">
    <div class="row-between" style="align-items: flex-start;">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <Icon name="terminal" size={20} />
          <h2>Hardware Laboratory</h2>
        </div>
        <p class="subtext">
          Every subsystem the engine actually inspects, with the raw diagnostic layers behind each
          verdict. Detection, driver state and functional verification are listed separately — a
          loaded driver never counts as working hardware.
        </p>
      </div>
      <div class="row" style="gap: 8px;">
        <button class="btn btn-sm" disabled={scanning} onclick={scan}>
          <Icon name="refresh" size={12} />
          {scanning ? "Inspecting…" : "Re-inspect"}
        </button>
        <button class="btn btn-primary btn-sm" onclick={() => onNavigate("smart_repair")}>
          <Icon name="sparkles" size={13} />
          Smart Repair
        </button>
      </div>
    </div>

    {#if report}
      <div class="row" style="gap: 8px; flex-wrap: wrap; margin-top: 14px;">
        <span class="badge badge-ok">{counts().healthy} healthy</span>
        <span class="badge badge-warn">{counts().repair} with repair candidates</span>
        {#if counts().issue > 0}<span class="badge badge-warn">{counts().issue} unexplained issue(s)</span>{/if}
        {#if counts().unsupported > 0}<span class="badge">{counts().unsupported} hardware limitation(s)</span>{/if}
        <span class="badge">{counts().total} inspected</span>
      </div>
      <div class="card-inset mono subtext" style="font-size: 11px; margin-top: 10px;">
        {report.profile.manufacturer} {report.profile.model} · {report.profile.distro_name} · kernel
        {report.profile.kernel_release} · scanned {report.scanned_at}
      </div>
    {/if}
  </div>

  {#if scanError}
    <div class="banner banner-danger">
      <div class="row">
        <Icon name="alert" size={16} />
        <span>Inspection failed: {scanError} — every subsystem state below is unknown, not healthy.</span>
      </div>
    </div>
  {/if}

  <div class="card row-between" style="gap: 10px; flex-wrap: wrap;">
    <div class="row" style="gap: 6px; flex-wrap: wrap;">
      {#each [
        { id: "all", label: "All" },
        { id: "repair", label: "Repair available" },
        { id: "issue", label: "Issue detected" },
        { id: "healthy", label: "Healthy" },
        { id: "unsupported", label: "Unsupported" },
      ] as opt}
        <button
          class="btn btn-sm {stateFilter === opt.id ? 'btn-primary' : ''}"
          onclick={() => (stateFilter = opt.id as typeof stateFilter)}
        >
          {opt.label}
        </button>
      {/each}
    </div>
    <input class="input" style="max-width: 320px;" placeholder="Filter by layer, symptom or evidence…" bind:value={search} />
  </div>

  {#if scanning && !report}
    <div class="card subtext">Inspecting kernel interfaces, drivers and devices…</div>
  {:else}
    <div class="col" style="gap: 10px;">
      {#each visible() as d, diagIndex (d.category + ":" + diagIndex)}
        {@const meta = stateMeta[stateOf(d)]}
        {@const lbl = labelFor(d)}
        <div class="card col" style="gap: 10px; border-left: 3px solid var(--border-strong);">
          <div class="row-between">
            <div class="row" style="gap: 10px;">
              <div class="brand-logo" style="width: 30px; height: 30px; background: var(--bg-inset); border: 1px solid var(--border);">
                <Icon name={lbl.icon} size={15} />
              </div>
              <div class="col" style="gap: 1px;">
                <strong>{lbl.title}</strong>
                <span class="mono subtext" style="font-size: 10.5px;">{d.category}</span>
              </div>
            </div>
            <span class="badge {meta.badge}">
              <Icon name={meta.icon} size={10} />
              {meta.label}
            </span>
          </div>

          <div class="col" style="gap: 2px;">
            <span>{d.problem_summary}</span>
            {#if d.root_cause}
              <span class="subtext">Root cause: {d.root_cause}</span>
            {/if}
          </div>

          {#if d.hardware_gap_explanation}
            <div class="card-inset col" style="gap: 2px;">
              <span class="subtext">Hardware limitation — no software repair exists</span>
              <span class="subtext">{d.hardware_gap_explanation}</span>
            </div>
          {/if}

          <details>
            <summary class="subtext" style="cursor: pointer;">
              {d.steps.length} diagnostic layer{d.steps.length === 1 ? "" : "s"} · {d.strategies.length}
              repair option{d.strategies.length === 1 ? "" : "s"}
            </summary>
            <div class="col" style="gap: 6px; margin-top: 8px;">
              {#each d.steps as step}
                <div class="card-inset col" style="gap: 3px;">
                  <div class="row-between">
                    <strong style="font-size: 12px;">{step.layer}</strong>
                    <span class="badge {statusBadge(step.status)}">{step.status.toUpperCase()}</span>
                  </div>
                  <span class="subtext">{step.summary}</span>
                  {#if step.evidence}
                    <span class="mono subtext" style="font-size: 11px;">{step.evidence}</span>
                  {/if}
                </div>
              {/each}

              {#each d.strategies as s}
                <div class="card-inset col" style="gap: 3px;">
                  <div class="row" style="gap: 6px; flex-wrap: wrap;">
                    <strong style="font-size: 12px;">{s.title}</strong>
                    <span class="badge badge-warn">{s.risk.replace(/_/g, " ")}</span>
                    {#if s.requires_privilege}<span class="badge">authorization</span>{/if}
                    {#if s.requires_reboot_for_full_effect}<span class="badge">restart</span>{/if}
                  </div>
                  <span class="subtext">{s.explanation}</span>
                  <span class="mono subtext" style="font-size: 11px;">Verification: {s.verification_hint}</span>
                </div>
              {/each}
            </div>
          </details>

          {#if d.strategies.length > 0}
            <div class="row" style="justify-content: flex-end;">
              <button class="btn btn-sm" onclick={() => reviewInSmartRepair(d.category)}>
                <Icon name="sparkles" size={12} />
                Review in Smart Repair
              </button>
            </div>
          {/if}
        </div>
      {:else}
        <div class="card subtext">No subsystem matches this filter.</div>
      {/each}
    </div>
  {/if}
</div>
