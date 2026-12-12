<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    KernelRegressionFinding,
    RepairStrategy,
    RepairTransactionRecord,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  let regressions = $state<KernelRegressionFinding[]>([]);
  let communityMatches = $state<RepairStrategy[]>([]);
  let history = $state<RepairTransactionRecord[]>([]);
  let sanitizedJson = $state("");
  let feedbackMsg = $state("");

  onMount(async () => {
    await refresh();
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
  }

  async function applyCommunityFix(s: RepairStrategy) {
    try {
      const res = await api.applyRepairStrategy("special_keys", s);
      feedbackMsg = res.message;
      await refresh();
    } catch (e) {
      feedbackMsg = String(e);
    }
  }

  async function undoTx(txId: string) {
    try {
      feedbackMsg = await api.rollbackRepairTransaction(txId);
      await refresh();
    } catch (e) {
      feedbackMsg = String(e);
    }
  }

  async function generateSanitizedExport() {
    const obj = await api.buildCommunityExport(
      "special_keys",
      history[0]?.strategy_id ?? "manual_verified_report",
      true,
      "Verified locally on hardware via KernelBridge"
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
          <h2>Community Intelligence, History & Packaging</h2>
        </div>
        <p class="subtext">
          Signed community fixes matched to your hardware, kernel-update regression alerts, transactional rollback log, and Linux distro packages.
        </p>
      </div>
      <button class="btn btn-sm" onclick={refresh}>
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
  <div class="card col" style="gap: 12px;">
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
  <div class="card col" style="gap: 12px;">
    <div class="row-between">
      <div class="col" style="gap: 2px;">
        <h3>Signed Community Fixes for Your Hardware</h3>
        <span class="subtext">Declarative, Ed25519-verified repair definitions — zero arbitrary shell scripts.</span>
      </div>
      <button class="btn btn-sm" onclick={generateSanitizedExport}>
        Export Sanitized Result
      </button>
    </div>

    {#if communityMatches.length === 0}
      <div class="card-inset subtext">No additional community entries matched this hardware profile.</div>
    {:else}
      <div class="col" style="gap: 8px;">
        {#each communityMatches as m}
          <div class="card-inset row-between">
            <div class="col" style="gap: 2px; flex: 1; padding-right: 12px;">
              <strong>{m.title}</strong>
              <span class="subtext">{m.explanation}</span>
            </div>
            <button class="btn btn-primary btn-sm" onclick={() => applyCommunityFix(m)}>
              Apply Fix
            </button>
          </div>
        {/each}
      </div>
    {/if}

    {#if sanitizedJson}
      <pre class="card-inset mono" style="font-size: 11.5px; overflow: auto; margin: 0;">{sanitizedJson}</pre>
    {/if}
  </div>

  <!-- Repair Transaction History & Rollback -->
  <div class="card col" style="gap: 12px;">
    <h3>Repair History & One-Click Rollback</h3>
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
              <button class="btn btn-danger btn-sm" onclick={() => undoTx(tx.id)}>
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

  <!-- Multi-Distro Packaging Info -->
  <div class="card col" style="gap: 12px;">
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
