<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { api } from "../lib/api";
  import type {
    RepairProgressEvent,
    SmartRepairBatchResult,
    SmartRepairCandidate,
    SmartRepairPlan,
  } from "../lib/types";

  interface RepairProgress {
    stage: string;
    message: string;
    step_index: number;
    total_steps: number;
  }

  let plan = $state<SmartRepairPlan | null>(null);
  let loading = $state(true);
  let loadError = $state("");
  let selected = $state<Set<string>>(new Set());
  let applying = $state(false);
  let batch = $state<SmartRepairBatchResult | null>(null);
  let progress = $state<RepairProgress | null>(null);
  let applyError = $state("");

  onMount(() => {
    const unlisten = listen<RepairProgress>("repair-progress", (ev) => {
      progress = ev.payload;
    });
    void refreshPlan();
    return () => {
      unlisten.then((u) => u());
    };
  });

  async function refreshPlan() {
    loading = true;
    loadError = "";
    try {
      plan = await api.planSmartRepairs();
      selected = new Set();
    } catch (e) {
      loadError = String(e);
    } finally {
      loading = false;
    }
  }

  function toggle(candidate: SmartRepairCandidate) {
    const next = new Set(selected);
    if (next.has(candidate.id)) {
      next.delete(candidate.id);
    } else {
      next.add(candidate.id);
    }
    selected = next;
  }

  function selectLowRisk() {
    if (!plan) return;
    selected = new Set(
      plan.candidates
        .filter((c) => c.strategy.risk === "low" && !c.requires_restart)
        .map((c) => c.id)
    );
  }

  function clearSelection() {
    selected = new Set();
  }

  function selectedCandidates(): SmartRepairCandidate[] {
    if (!plan) return [];
    return plan.candidates.filter((c) => selected.has(c.id));
  }

  async function applySelected() {
    const picks = selectedCandidates();
    if (picks.length === 0) return;
    const privileged = picks.filter((c) => c.requires_privilege).length;
    const reboot = picks.filter((c) => c.requires_restart).length;
    const connectivity = picks.filter((c) => c.may_interrupt_connectivity).length;
    const warnings: string[] = [];
    if (privileged) warnings.push(`${privileged} need administrator authorization (Polkit)`);
    if (reboot) warnings.push(`${reboot} require a restart to take full effect`);
    if (connectivity) warnings.push(`${connectivity} may briefly interrupt network connectivity`);
    const confirmText =
      `Apply ${picks.length} repair${picks.length === 1 ? "" : "s"}?\n\n` +
      (warnings.length ? warnings.join("\n") + "\n\n" : "") +
      "Each repair is backed up, applied, and rolled back independently if it fails.";

    if (!window.confirm(confirmText)) return;

    applying = true;
    applyError = "";
    batch = null;
    progress = null;
    try {
      batch = await api.executeSmartRepairs(picks);
      await refreshPlan();
    } catch (e) {
      applyError = String(e);
    } finally {
      applying = false;
    }
  }

  function badgeFor(candidate: SmartRepairCandidate) {
    if (candidate.strategy.risk === "low") return "badge-ok";
    if (candidate.strategy.risk === "medium") return "badge-warn";
    return "badge-danger";
  }

  function resultBadge(result: SmartRepairBatchResult["results"][number]) {
    if (result.skipped_lock_conflict) return "badge-warn";
    if (result.rolled_back) return "badge-danger";
    if (result.applied && result.verified) return "badge-ok";
    if (result.applied) return "badge-warn";
    return "badge-danger";
  }

  function resultState(result: SmartRepairBatchResult["results"][number]) {
    if (result.skipped_lock_conflict) return "Skipped (subsystem busy)";
    if (result.rolled_back) return "Failed & rolled back";
    if (result.applied && result.verified) return "Applied & verified";
    if (result.applied && result.requires_reboot) return "Applied — restart required";
    if (result.applied) return "Applied — not verified";
    return "Failed";
  }
</script>

<div class="page-container">
  <div class="card">
    <div class="row-between">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <Icon name="sparkles" size={20} />
          <h2>Smart Repair</h2>
        </div>
        <p class="subtext">
          One ranked plan across every checked subsystem. Each candidate shows the evidence behind
          it — never a made-up confidence score. Repairs are applied one at a time through the
          privileged helper, backed up, and rolled back independently.
        </p>
      </div>
      <button class="btn btn-sm" onclick={refreshPlan} disabled={loading || applying}>
        <Icon name="refresh" size={12} />
        Rebuild Plan
      </button>
    </div>
  </div>

  {#if loading}
    <div class="card col" style="gap: 8px;">
      <span class="subtext">Diagnosing every subsystem and ranking repair candidates…</span>
    </div>
  {:else if loadError}
    <div class="banner banner-danger">
      <div class="row">
        <Icon name="alert" size={16} />
        <span>Plan failed: {loadError}</span>
      </div>
    </div>
  {:else if plan}
    <div class="card-inset mono subtext" style="font-size: 11.5px;">
      {plan.machine.model} · {plan.machine.distro} · kernel {plan.machine.kernel} · {plan.machine.desktop}
    </div>

    {#if plan.candidates.length === 0}
      <div class="card col" style="gap: 8px;">
        <div class="row" style="gap: 8px;">
          <Icon name="check" size={16} />
          <strong>No repairable issues found</strong>
        </div>
        <p class="subtext">
          {plan.healthy_categories.length} checked subsystem{plan.healthy_categories.length === 1 ? "" : "s"}
          reported healthy: {plan.healthy_categories.join(", ") || "none"}.
          {#if plan.hardware_gaps.length > 0}
            {plan.hardware_gaps.length} hardware limitation{plan.hardware_gaps.length === 1 ? "" : "s"} cannot be repaired by software (see below).
          {/if}
        </p>
      </div>
    {:else}
      <div class="card">
        <div class="row-between">
          <strong>{plan.candidates.length} repair candidate{plan.candidates.length === 1 ? "" : "s"}, ranked safest first</strong>
          <div class="row" style="gap: 8px;">
            <button class="btn btn-sm" onclick={selectLowRisk}>Select low-risk, no-restart</button>
            <button class="btn btn-sm" onclick={clearSelection} disabled={selected.size === 0}>Clear</button>
            <button class="btn btn-primary btn-sm" onclick={applySelected} disabled={selected.size === 0 || applying}>
              <Icon name="wrench" size={13} />
              {applying ? "Applying…" : `Apply ${selected.size || ""} selected`}
            </button>
          </div>
        </div>
      </div>

      {#if applying && progress}
        <div class="card-inset col" style="gap: 4px;">
          <div class="row-between">
            <span class="subtext">{progress.message}</span>
            <span class="mono subtext">{progress.step_index}/{progress.total_steps}</span>
          </div>
          <div class="vu-meter-bar">
            <div
              class="vu-meter-fill"
              style="width: {progress.total_steps > 0 ? Math.round((progress.step_index / progress.total_steps) * 100) : 0}%"
            ></div>
          </div>
        </div>
      {/if}

      {#if applyError}
        <div class="banner banner-danger">
          <div class="row">
            <Icon name="alert" size={16} />
            <span>{applyError}</span>
          </div>
        </div>
      {/if}

      <div class="col" style="gap: 10px;">
        {#each plan.candidates as candidate (candidate.id)}
          <div class="card col" style="gap: 10px; border-left: 3px solid var(--border-strong);">
            <div class="row-between">
              <label class="row" style="gap: 10px; cursor: pointer;">
                <input
                  type="checkbox"
                  checked={selected.has(candidate.id)}
                  onchange={() => toggle(candidate)}
                  disabled={applying}
                />
                <strong>{candidate.title}</strong>
              </label>
              <div class="row" style="gap: 6px;">
                <span class="badge {badgeFor(candidate)}">{candidate.strategy.risk.replace("_", " ")}</span>
                {#if candidate.requires_restart}<span class="badge">restart</span>{/if}
                {#if candidate.requires_privilege}<span class="badge">authorization</span>{/if}
                {#if candidate.may_interrupt_connectivity}<span class="badge">may drop link</span>{/if}
              </div>
            </div>

            <div class="grid-2" style="gap: 8px;">
              <div class="card-inset col" style="gap: 2px;">
                <span class="subtext">Detected problem</span>
                <span>{candidate.problem}</span>
              </div>
              <div class="card-inset col" style="gap: 2px;">
                <span class="subtext">Likely cause</span>
                <span>{candidate.likely_cause}</span>
              </div>
            </div>

            <details>
              <summary class="subtext" style="cursor: pointer;">Evidence, side effects & verification</summary>
              <div class="col" style="gap: 6px; margin-top: 8px;">
                <div class="card-inset col" style="gap: 2px;">
                  <span class="subtext">Why this candidate is ranked here</span>
                  <span>{candidate.rank_basis}</span>
                </div>
                <div class="card-inset col" style="gap: 2px;">
                  <span class="subtext">Diagnostic evidence</span>
                  {#each candidate.evidence as line}
                    <span class="mono" style="font-size: 11.5px;">{line}</span>
                  {/each}
                </div>
                {#if candidate.side_effects.length > 0}
                  <div class="card-inset col" style="gap: 2px;">
                    <span class="subtext">Side effects</span>
                    {#each candidate.side_effects as effect}
                      <span>· {effect}</span>
                    {/each}
                  </div>
                {/if}
                <div class="card-inset col" style="gap: 2px;">
                  <span class="subtext">How it will be verified</span>
                  <span>{candidate.verification_note}</span>
                </div>
              </div>
            </details>
          </div>
        {/each}
      </div>
    {/if}

    {#if plan.hardware_gaps.length > 0}
      <div class="card col" style="gap: 8px;">
        <div class="row" style="gap: 8px;">
          <Icon name="alert" size={16} />
          <strong>Hardware limitations (not repairable by software)</strong>
        </div>
        {#each plan.hardware_gaps as gap}
          <div class="card-inset col" style="gap: 2px;">
            <span class="mono subtext">{gap.category}</span>
            <span class="subtext">{gap.explanation}</span>
          </div>
        {/each}
      </div>
    {/if}

    {#if batch}
      <div class="card col" style="gap: 10px;">
        <div class="row-between">
          <strong>Batch result</strong>
          <div class="row" style="gap: 6px;">
            <span class="badge badge-ok">{batch.applied_count} applied</span>
            <span class="badge">{batch.verified_count} verified</span>
            {#if batch.failed_count > 0}<span class="badge badge-danger">{batch.failed_count} failed</span>{/if}
            {#if batch.skipped_count > 0}<span class="badge badge-warn">{batch.skipped_count} skipped</span>{/if}
          </div>
        </div>
        {#each batch.results as result}
          <div class="card-inset col" style="gap: 4px;">
            <div class="row-between">
              <strong>{result.title}</strong>
              <span class="badge {resultBadge(result)}">{resultState(result)}</span>
            </div>
            <span class="subtext">{result.message}</span>
          </div>
        {/each}
      </div>
    {/if}
  {/if}
</div>
