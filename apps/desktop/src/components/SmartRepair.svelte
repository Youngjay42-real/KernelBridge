<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { api } from "../lib/api";
  import type {
    HardwareCategory,
    RepairProgressEvent,
    SmartBatchProgress,
    SmartPlanProgress,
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

  let {
    initialCategory = null,
  }: {
    initialCategory?: HardwareCategory | null;
  } = $props();

  let plan = $state<SmartRepairPlan | null>(null);
  // Set when the user arrives from a Hardware Laboratory card ("Review in Smart
  // Repair") so the plan opens on that subsystem instead of the whole machine.
  // `undefined` means "follow the prop"; `null` means "the user cleared it".
  let focusOverride = $state<HardwareCategory | null | undefined>(undefined);
  let focusCategory = $derived(focusOverride === undefined ? initialCategory : focusOverride);
  let loading = $state(true);
  let loadError = $state("");
  let selected = $state<Set<string>>(new Set());
  let applying = $state(false);
  let batch = $state<SmartRepairBatchResult | null>(null);
  let progress = $state<RepairProgress | null>(null);
  let applyError = $state("");
  // In-app confirmation. `window.confirm` is a no-op inside a Tauri webview
  // (the dialog never renders and the call answers "cancelled"), which silently
  // swallowed every Apply click, so the consequences are shown here instead.
  let confirmOpen = $state(false);
  let confirmWarnings = $state<string[]>([]);
  let pendingPicks = $state<SmartRepairCandidate[]>([]);
  // Stage-by-stage feedback. Planning emits one event per inspected subsystem,
  // applying emits one before and one after each selected repair.
  let planProgress = $state<SmartPlanProgress | null>(null);
  let batchProgress = $state<SmartBatchProgress | null>(null);

  let planPct = $derived(
    planProgress && planProgress.total_steps > 0
      ? Math.round((planProgress.step_index / planProgress.total_steps) * 100)
      : 0
  );
  let batchPct = $derived(
    batchProgress && batchProgress.total_steps > 0
      ? Math.round(
          (Math.min(batchProgress.step_index, batchProgress.total_steps) /
            batchProgress.total_steps) *
            100
        )
      : 0
  );
  let stepPct = $derived(
    progress && progress.total_steps > 0
      ? Math.round((progress.step_index / progress.total_steps) * 100)
      : 0
  );
  // List keys below include the index as a belt-and-braces guard: candidate
  // ids are unique by construction in the backend, but a duplicate key throws
  // `each_key_duplicate` and takes the whole workspace down, so the UI never
  // trusts the payload enough to crash on it.
  let visibleCandidates = $derived(
    plan
      ? focusCategory
        ? plan.candidates.filter((c) => c.category === focusCategory)
        : plan.candidates
      : []
  );

  onMount(() => {
    const unlistenProgress = listen<RepairProgress>("repair-progress", (ev) => {
      progress = ev.payload;
    });
    const unlistenPlan = listen<SmartPlanProgress>("smart-plan-progress", (ev) => {
      planProgress = ev.payload;
    });
    const unlistenBatch = listen<SmartBatchProgress>("smart-batch-progress", (ev) => {
      batchProgress = ev.payload;
    });
    void refreshPlan();
    return () => {
      unlistenProgress.then((u) => u());
      unlistenPlan.then((u) => u());
      unlistenBatch.then((u) => u());
    };
  });

  function withTimeout<T>(promise: Promise<T>, ms: number, message: string): Promise<T> {
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(message)), ms);
      promise.then(
        (value) => {
          clearTimeout(timer);
          resolve(value);
        },
        (error) => {
          clearTimeout(timer);
          reject(error);
        }
      );
    });
  }

  async function refreshPlan() {
    loading = true;
    loadError = "";
    planProgress = null;
    try {
      // A hung backend must surface as an error, not as a permanent "inspecting…"
      // card that looks like the click did nothing.
      plan = await withTimeout(
        api.planSmartRepairs(),
        60000,
        "Planning took longer than 60 s and was abandoned. Press Rebuild Plan to retry."
      );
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
      visibleCandidates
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

  function requestApply() {
    if (applying || confirmOpen) return;
    const picks = selectedCandidates();
    if (picks.length === 0) return;
    const privileged = picks.filter((c) => c.requires_privilege).length;
    const reboot = picks.filter((c) => c.requires_restart).length;
    const connectivity = picks.filter((c) => c.may_interrupt_connectivity).length;
    const warnings: string[] = [];
    if (privileged) warnings.push(`${privileged} need administrator authorization (Polkit)`);
    if (reboot) warnings.push(`${reboot} require a restart to take full effect`);
    if (connectivity) warnings.push(`${connectivity} may briefly interrupt network connectivity`);
    pendingPicks = picks;
    confirmWarnings = warnings;
    confirmOpen = true;
  }

  function cancelApply() {
    confirmOpen = false;
    pendingPicks = [];
    confirmWarnings = [];
  }

  async function confirmApply() {
    const picks = pendingPicks;
    if (picks.length === 0) return;
    confirmOpen = false;
    applying = true;
    applyError = "";
    batch = null;
    progress = null;
    batchProgress = null;
    try {
      batch = await api.executeSmartRepairs(picks);
      await refreshPlan();
    } catch (e) {
      applyError = String(e);
    } finally {
      applying = false;
      pendingPicks = [];
      confirmWarnings = [];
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
      <div class="progress-meta">
        <span class="progress-stage">
          <span class="stage-dot"></span>
          <span class="subtext">
            {planProgress ? planProgress.message : "Starting subsystem diagnosis…"}
          </span>
        </span>
        {#if planProgress}
          <span class="mono subtext">{planProgress.step_index}/{planProgress.total_steps}</span>
        {/if}
      </div>
      <div class="progress-track" class:is-indeterminate={!planProgress}>
        <div class="progress-fill" style={planProgress ? `width: ${planPct}%` : ""}></div>
      </div>
      <span class="subtext" style="font-size: 11.5px;">
        Inspecting 13 subsystems, then ranking every candidate by risk, restart and connectivity
        impact.
      </span>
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

    {#if focusCategory}
      <div class="card-inset row-between">
        <span class="subtext">
          Focused on <strong>{focusCategory.replace(/_/g, " ")}</strong> — {visibleCandidates.length} of
          {plan.candidates.length} candidate{plan.candidates.length === 1 ? "" : "s"} on this machine
        </span>
        <button class="btn btn-sm" onclick={() => (focusOverride = null)}>Show all candidates</button>
      </div>
    {/if}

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
          <strong>
            {visibleCandidates.length} repair candidate{visibleCandidates.length === 1 ? "" : "s"}{focusCategory
              ? ` for ${focusCategory.replace(/_/g, " ")}`
              : ""}, ranked safest first
          </strong>
          <div class="row" style="gap: 8px;">
            <button class="btn btn-sm" onclick={selectLowRisk}>Select low-risk, no-restart</button>
            <button class="btn btn-sm" onclick={clearSelection} disabled={selected.size === 0}>Clear</button>
            <button class="btn btn-primary btn-sm" onclick={requestApply} disabled={selected.size === 0 || applying || confirmOpen}>
              <Icon name="wrench" size={13} />
              {applying ? "Applying…" : `Apply ${selected.size || ""} selected`}
            </button>
          </div>
        </div>
      </div>

      {#if confirmOpen}
        <div class="card col" style="gap: 10px; border-left: 3px solid var(--accent);">
          <div class="row" style="gap: 8px;">
            <Icon name="alert" size={16} />
            <strong>Confirm {pendingPicks.length} repair{pendingPicks.length === 1 ? "" : "s"}</strong>
          </div>
          {#each pendingPicks as pick, pickIndex (pick.category + ":" + pick.id + ":" + pickIndex)}
            <span class="mono subtext" style="font-size: 11.5px;">
              · [{pick.subsystem}] {pick.title}
            </span>
          {/each}
          {#if confirmWarnings.length > 0}
            <div class="col" style="gap: 2px;">
              {#each confirmWarnings as warning}
                <span class="subtext">· {warning}</span>
              {/each}
            </div>
          {/if}
          <span class="subtext">
            Each repair is backed up first, applied through the privileged helper, and rolled back
            on its own if it fails. Anything that cannot be verified on the spot will say so.
          </span>
          <div class="row" style="gap: 8px;">
            <button class="btn btn-primary btn-sm" onclick={confirmApply}>
              <Icon name="wrench" size={13} />
              Apply {pendingPicks.length} repair{pendingPicks.length === 1 ? "" : "s"}
            </button>
            <button class="btn btn-sm" onclick={cancelApply}>Cancel</button>
          </div>
        </div>
      {/if}

      {#if applying}
        <div class="card col" style="gap: 8px;">
          <div class="progress-meta">
            <span class="progress-stage">
              <span class="stage-dot"></span>
              <span class="subtext">
                {batchProgress ? batchProgress.message : "Preparing the repair batch…"}
              </span>
            </span>
            {#if batchProgress}
              <span class="mono subtext">
                {Math.min(batchProgress.step_index, batchProgress.total_steps)}/{batchProgress.total_steps}
              </span>
            {/if}
          </div>
          <div class="progress-track" class:is-indeterminate={!batchProgress}>
            <div class="progress-fill" style={batchProgress ? `width: ${batchPct}%` : ""}></div>
          </div>
          {#if progress}
            <div class="col" style="gap: 4px;">
              <div class="progress-meta">
                <span class="subtext">{progress.message}</span>
                <span class="mono subtext">{progress.step_index}/{progress.total_steps}</span>
              </div>
              <div class="progress-track" style="height: 4px;">
                <div class="progress-fill" style="width: {stepPct}%"></div>
              </div>
            </div>
          {/if}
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

      {#if visibleCandidates.length === 0}
        <div class="card col" style="gap: 8px;">
          <div class="row" style="gap: 8px;">
            <Icon name="info" size={16} />
            <strong>No repairable candidate for {focusCategory?.replace(/_/g, " ")}</strong>
          </div>
          <span class="subtext">
            The scan found nothing this engine can safely change for that subsystem, even though other
            subsystems have candidates. Nothing was skipped silently.
          </span>
          <div class="row">
            <button class="btn btn-sm" onclick={() => (focusOverride = null)}>Show all candidates</button>
          </div>
        </div>
      {/if}

      <div class="col" style="gap: 10px;">
        {#each visibleCandidates as candidate, candidateIndex (candidate.category + ":" + candidate.id + ":" + candidateIndex)}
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
