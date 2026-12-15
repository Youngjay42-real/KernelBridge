<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    CommunityMatch,
    HardwareCategory,
    KernelRegressionFinding,
    RepairTransactionRecord,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  let {
    focus = null,
  }: {
    focus?: "regressions" | "community" | "history" | "export" | "packages" | null;
  } = $props();

  let regressions = $state<KernelRegressionFinding[]>([]);
  let communityMatches = $state<CommunityMatch[]>([]);
  let history = $state<RepairTransactionRecord[]>([]);
  let sanitizedJson = $state("");
  let feedbackMsg = $state("");
  let busy = $state("");

  // Exporting a submission claims a repair was verified. The user must assert
  // that themselves; we never pre-tick it on their behalf.
  let verifiedLocally = $state(false);
  let exportCategory = $state<HardwareCategory | null>(null);
  let exportStrategyId = $state("");

  onMount(async () => {
    await refresh();
    if (focus) {
      document.getElementById(`sys-${focus}`)?.scrollIntoView({ behavior: "smooth", block: "start" });
    }
  });

  async function refresh() {
    const [regs, comm, hist] = await Promise.all([
      api.detectRegressions(),
      api.listCommunityMatches(),
      api.listRepairHistory(),
    ]);
    regressions = regs;
    communityMatches = comm;
    history = hist;
    syncExportTargets();
  }

  // Transaction rows persist the category as a plain string; only accept values
  // that are real categories instead of casting unknown ones.
  function asCategory(value: string): HardwareCategory | null {
    const known: HardwareCategory[] = [
      "special_keys",
      "microphone",
      "speakers",
      "headphones",
      "privacy_screen",
      "fingerprint",
      "facial_recognition",
      "wifi",
      "bluetooth",
      "touchscreen",
      "touchpad",
      "keyboard_backlight",
      "screen_rotation",
      "tablet_mode",
      "external_display",
      "webcam",
      "power_suspend",
      "graphics",
      "usb_dock",
    ];
    return known.find((c) => c === value) ?? null;
  }

  function syncExportTargets() {
    const categories = new Set<HardwareCategory>();
    for (const tx of history) {
      const cat = asCategory(tx.category);
      if (cat) categories.add(cat);
    }
    for (const m of communityMatches) categories.add(m.category);
    if (!exportCategory || !categories.has(exportCategory)) {
      exportCategory =
        asCategory(history[0]?.category ?? "") ?? communityMatches[0]?.category ?? null;
    }
    if (!exportStrategyId) {
      exportStrategyId = history[0]?.strategy_id ?? communityMatches[0]?.strategy.id ?? "";
    }
  }

  function exportCandidates() {
    const out: { id: string; label: string; category: HardwareCategory }[] = [];
    for (const tx of history) {
      const cat = asCategory(tx.category);
      if (!cat) continue;
      out.push({
        id: tx.strategy_id,
        label: `${cat.replace(/_/g, " ")} · ${tx.strategy_title}`,
        category: cat,
      });
    }
    for (const m of communityMatches) {
      if (!out.some((o) => o.id === m.strategy.id && o.category === m.category)) {
        out.push({
          id: m.strategy.id,
          label: `${m.category.replace(/_/g, " ")} · ${m.strategy.title}`,
          category: m.category,
        });
      }
    }
    return out;
  }

  async function applyCommunityFix(match: CommunityMatch) {
    busy = match.strategy.id;
    try {
      const res = await api.applyRepairStrategy(match.category, match.strategy);
      feedbackMsg = res.message;
      await refresh();
    } catch (e) {
      feedbackMsg = String(e);
    } finally {
      busy = "";
    }
  }

  async function undoTx(txId: string) {
    busy = txId;
    try {
      feedbackMsg = await api.rollbackRepairTransaction(txId);
      await refresh();
    } catch (e) {
      feedbackMsg = String(e);
    } finally {
      busy = "";
    }
  }

  async function generateSanitizedExport() {
    const candidate = exportCandidates().find(
      (c) => c.id === exportStrategyId && (!exportCategory || c.category === exportCategory)
    );
    if (!candidate) return;
    const obj = await api.buildCommunityExport(
      candidate.category,
      candidate.id,
      verifiedLocally,
      verifiedLocally
        ? "Repair applied and manually verified working on this machine"
        : "Repair applied, functional verification not performed by the reporter"
    );
    sanitizedJson = JSON.stringify(obj, null, 2);
  }
</script>

<div class="page-container">
  <div class="card">
    <div class="row-between">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <Icon name="history" size={20} />
          <h2>History, Community Registry & Packaging</h2>
        </div>
        <p class="subtext">
          Kernel-update regression alerts, hardware-matched community repair definitions, the
          transactional rollback log, and Linux package formats.
        </p>
      </div>
      <button class="btn btn-sm" onclick={refresh} disabled={Boolean(busy)}>
        <Icon name="refresh" size={12} />
        Refresh
      </button>
    </div>
  </div>

  {#if feedbackMsg}
    <div class="banner banner-warning">
      <div class="row">
        <Icon name="alert" size={16} />
        <span>{feedbackMsg}</span>
      </div>
    </div>
  {/if}

  <!-- Kernel Regressions -->
  <div class="card col" id="sys-regressions" style="gap: 12px;">
    <div class="row-between">
      <h3>Kernel Update Regression Checks</h3>
      <span class="badge">{regressions.length} finding(s)</span>
    </div>

    {#if regressions.length === 0}
      <div class="card-inset subtext">
        No kernel-update regressions detected compared to recorded hardware snapshots.
      </div>
    {:else}
      <div class="col" style="gap: 8px;">
        {#each regressions as r}
          <div class="card-inset col" style="gap: 6px;">
            <div class="row-between">
              <strong>{r.affected_area}</strong>
              <span class="mono subtext" style="font-size: 11.5px;">Kernel {r.current_kernel}</span>
            </div>
            <div class="subtext">{r.evidence}</div>
            <div class="row" style="gap: 6px; flex-wrap: wrap;">
              {#each r.fix_paths as fp}
                <span class="badge badge-warn">{fp.title}</span>
              {/each}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  <!-- Community Repair Registry -->
  <div class="card col" id="sys-community" style="gap: 12px;">
    <div class="row-between">
      <div class="col" style="gap: 2px;">
        <h3>Community Fixes Matching This Hardware</h3>
        <span class="subtext">
          Built-in declarative repair definitions whose hardware criteria match this machine. Every
          operation is a typed, allow-listed variant — never a shell script. These bundled entries
          ship inside the binary and are not signature-checked at runtime; signed-bundle loading is
          a separate, not-yet-wired path.
        </span>
      </div>
    </div>

    {#if communityMatches.length === 0}
      <div class="card-inset subtext">No built-in community entries matched this hardware profile.</div>
    {:else}
      <div class="col" style="gap: 8px;">
        {#each communityMatches as m, matchIndex (m.category + ":" + m.strategy.id + ":" + matchIndex)}
          <div class="card-inset row-between">
            <div class="col" style="gap: 2px; flex: 1; padding-right: 12px;">
              <div class="row" style="gap: 6px;">
                <strong>{m.strategy.title}</strong>
                <span class="badge mono" style="font-size: 10px;">{m.category.replace(/_/g, " ")}</span>
                {#if m.strategy.requires_privilege}<span class="badge">authorization</span>{/if}
                {#if m.strategy.requires_reboot_for_full_effect}<span class="badge">restart</span>{/if}
              </div>
              <span class="subtext">{m.strategy.explanation}</span>
            </div>
            <button
              class="btn btn-primary btn-sm"
              onclick={() => applyCommunityFix(m)}
              disabled={Boolean(busy)}
            >
              {busy === m.strategy.id ? "Applying…" : "Apply Fix"}
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </div>

  <!-- Repair Transaction History & Rollback -->
  <div class="card col" id="sys-history" style="gap: 12px;">
    <h3>Repair History & Rollback</h3>
    {#if history.length === 0}
      <div class="card-inset subtext">No repairs have been applied yet. Every repair creates an automatic configuration backup.</div>
    {:else}
      <div class="col" style="gap: 8px;">
        {#each history as tx}
          <div class="card-inset row-between">
            <div class="col" style="gap: 2px;">
              <strong>{tx.strategy_title}</strong>
              <span class="mono subtext" style="font-size: 11px;">
                {tx.category} · {tx.status} · {tx.timestamp}
              </span>
            </div>
            {#if tx.status !== "rolled_back"}
              <button class="btn btn-danger btn-sm" onclick={() => undoTx(tx.id)} disabled={Boolean(busy)}>
                <Icon name="undo" size={12} />
                Undo
              </button>
            {:else}
              <span class="badge">Rolled Back</span>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>

  <!-- Sanitized submission export -->
  <div class="card col" id="sys-export" style="gap: 12px;">
    <div class="col" style="gap: 2px;">
      <h3>Export a Sanitized Result</h3>
      <span class="subtext">
        Produces a privacy-scrubbed report (model, distro, kernel, codec/USB IDs only — no hostname,
        username, serials, MAC addresses, or raw logs). Nothing leaves this machine until you copy it
        somewhere yourself.
      </span>
    </div>

    {#if exportCandidates().length === 0}
      <div class="card-inset subtext">
        Nothing to export yet: apply a repair or match a community entry first.
      </div>
    {:else}
      <div class="row" style="gap: 10px; flex-wrap: wrap; align-items: center;">
        <select
          class="input"
          value={exportStrategyId}
          onchange={(e) => {
            exportStrategyId = e.currentTarget.value;
            const picked = exportCandidates().find((c) => c.id === exportStrategyId);
            exportCategory = picked?.category ?? exportCategory;
          }}
        >
          {#each exportCandidates() as opt}
            <option value={opt.id}>{opt.label}</option>
          {/each}
        </select>
        <label class="row" style="gap: 8px; cursor: pointer;">
          <input type="checkbox" bind:checked={verifiedLocally} />
          <span class="subtext">I verified this repair works on this machine</span>
        </label>
        <button class="btn btn-sm" onclick={generateSanitizedExport}>
          <Icon name="package" size={12} />
          Build Report
        </button>
      </div>
      <p class="subtext" style="font-size: 11.5px;">
        Leaving the box unchecked marks the submission as applied-but-unverified, which is the
        honest state when only the command or driver reload was observed.
      </p>
    {/if}

    {#if sanitizedJson}
      <pre class="card-inset mono" style="font-size: 11.5px; overflow: auto; margin: 0;">{sanitizedJson}</pre>
    {/if}
  </div>

  <!-- Multi-Distro Packaging Info -->
  <div class="card col" id="sys-packages" style="gap: 12px;">
    <div class="row-between">
      <div class="row" style="gap: 8px;">
        <Icon name="package" size={18} />
        <h3>Linux Distribution Packages</h3>
      </div>
      <span class="badge badge-ok">Universal Linux Support</span>
    </div>
    <p class="subtext">
      KernelBridge builds native packages for Debian/Ubuntu/Mint (<code>.deb</code>), Fedora/RHEL (<code>.rpm</code>), and universal Linux (<code>.AppImage</code>) with <code>kernelbridge-repaird</code> and Polkit policy bundled.
    </p>
    <div class="grid-3">
      <div class="card-inset col" style="gap: 4px;">
        <strong>Debian / Ubuntu / Mint</strong>
        <span class="mono subtext" style="font-size: 11px;">sudo apt install ./KernelBridge_*.deb</span>
      </div>
      <div class="card-inset col" style="gap: 4px;">
        <strong>Fedora / Nobara / RHEL</strong>
        <span class="mono subtext" style="font-size: 11px;">sudo dnf install ./KernelBridge-*.rpm</span>
      </div>
      <div class="card-inset col" style="gap: 4px;">
        <strong>Any Linux Distro (Arch, openSUSE, Ryoku)</strong>
        <span class="mono subtext" style="font-size: 11px;">chmod +x KernelBridge_*.AppImage</span>
      </div>
    </div>
  </div>
</div>
