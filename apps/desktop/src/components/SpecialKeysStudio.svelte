<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import type {
    DiagnosisReport,
    DiscoveryOutcome,
    KeyMappingConflict,
    KeyMappingRecord,
    KeyProfileRecord,
    SpecialKeyFamily,
  } from "../lib/types";
  import Icon from "./Icon.svelte";

  const presetButtons: {
    id: string;
    label: string;
    family: SpecialKeyFamily;
    defaultKeycode: string;
    defaultActionKind: string;
    defaultActionValue: string;
  }[] = [
    { id: "side_vol_up", label: "Side Volume +", family: "side_volume", defaultKeycode: "KEY_VOLUMEUP", defaultActionKind: "system_action", defaultActionValue: "volume_up" },
    { id: "side_vol_dn", label: "Side Volume −", family: "side_volume", defaultKeycode: "KEY_VOLUMEDOWN", defaultActionKind: "system_action", defaultActionValue: "volume_down" },
    { id: "f2_privacy", label: "F2 Privacy Screen", family: "privacy_screen", defaultKeycode: "KEY_PRIVACY_SCREEN_TOGGLE", defaultActionKind: "system_action", defaultActionValue: "privacy_screen_toggle" },
    { id: "f12_cal", label: "F12 Calendar", family: "calendar", defaultKeycode: "KEY_CALENDAR", defaultActionKind: "system_action", defaultActionValue: "open_calendar" },
    { id: "call_answer", label: "Answer Call", family: "answer_call", defaultKeycode: "KEY_PICKUP_PHONE", defaultActionKind: "launch_app", defaultActionValue: "xdg-open tel:" },
    { id: "call_hangup", label: "Hang Up Call", family: "hang_up", defaultKeycode: "KEY_HANGUP_PHONE", defaultActionKind: "system_action", defaultActionValue: "lock_screen" },
    { id: "f7_monitor", label: "External Monitor", family: "external_monitor", defaultKeycode: "KEY_SWITCHVIDEOMODE", defaultActionKind: "system_action", defaultActionValue: "switch_display" },
    { id: "f8_micmute", label: "Mic Mute Button", family: "mic_mute", defaultKeycode: "KEY_MICMUTE", defaultActionKind: "system_action", defaultActionValue: "mic_mute_toggle" },
  ];

  let profiles = $state<KeyProfileRecord[]>([]);
  let activeProfileId = $state("default");
  let mappings = $state<KeyMappingRecord[]>([]);
  let conflicts = $state<KeyMappingConflict[]>([]);
  let selectedButton = $state(presetButtons[0]);

  let discovering = $state(false);
  let discovery = $state<DiscoveryOutcome | null>(null);
  let diagnosis = $state<DiagnosisReport | null>(null);

  // Editor states
  let formLabel = $state("Side Volume +");
  let formDeviceMatch = $state("Intel HID events");
  let formKeycode = $state("KEY_VOLUMEUP");
  let formScancode = $state("");
  let formTrigger = $state("single_press");
  let formHoldMs = $state(500);
  let formActionKind = $state("system_action");
  let formActionValue = $state("volume_up");
  let statusMessage = $state("");
  let repairMessage = $state("");

  onMount(async () => {
    await refreshData();
    await selectButton(selectedButton);
  });

  async function refreshData() {
    profiles = await api.listKeyProfiles();
    const active = profiles.find((p) => p.active);
    if (active) activeProfileId = active.id;
    mappings = await api.listKeyMappings(activeProfileId);
    conflicts = await api.checkMappingConflicts(activeProfileId);
  }

  async function selectButton(btn: (typeof presetButtons)[number]) {
    selectedButton = btn;
    formLabel = btn.label;
    formKeycode = btn.defaultKeycode;
    formActionKind = btn.defaultActionKind;
    formActionValue = btn.defaultActionValue;
    diagnosis = await api.diagnoseCategory({
      category: "special_keys",
      specialFamily: btn.family,
    });
  }

  async function runDiscovery() {
    discovering = true;
    statusMessage = "";
    repairMessage = "";
    try {
      const res = await api.discoverSpecialButton(6000, true);
      discovery = res;
      if (res.captured && res.events.length > 0) {
        const first = res.events[0];
        formDeviceMatch = first.device_name;
        formKeycode = first.keycode_name;
        formScancode = first.scancode_hex ?? "";
        formLabel = `Button (${first.keycode_name})`;
        diagnosis = await api.diagnoseCategory({
          category: "special_keys",
          specialFamily: selectedButton.family,
          discoveredScancode: first.scancode_hex ?? null,
          discoveredDevice: first.device_name,
        });
      }
    } catch (e) {
      statusMessage = String(e);
    } finally {
      discovering = false;
    }
  }

  async function applyRepairAction(stratIndex: number) {
    if (!diagnosis) return;
    const strat = diagnosis.strategies[stratIndex];
    if (!strat) return;
    repairMessage = "Applying driver repair...";
    try {
      const res = await api.applyRepairStrategy("special_keys", strat);
      repairMessage = res.message;
      await selectButton(selectedButton);
    } catch (e) {
      repairMessage = String(e);
    }
  }

  async function saveMapping() {
    const rec: KeyMappingRecord = {
      id: "",
      profile_id: activeProfileId,
      button_label: formLabel,
      source_device_match: formDeviceMatch,
      source_scancode: formScancode ? formScancode : null,
      source_keycode: formKeycode,
      trigger_mode: formTrigger,
      hold_ms: Number(formHoldMs),
      action_kind: formActionKind,
      action_value: formActionValue,
      enabled: true,
      updated_at: "",
    };
    await api.saveKeyMapping(rec);
    await refreshData();
    const bundle = await api.exportPersistentRemaps(activeProfileId);
    statusMessage =
      `Rule stored locally in ${bundle.config_path}. ` +
      `A systemd unit draft was written to ${bundle.systemd_unit_path}, but it is NOT enabled and ` +
      `the remap daemon is not implemented yet, so this rule does not run automatically yet.`;
  }

  async function deleteMapping(id: string) {
    await api.deleteKeyMapping(id);
    await refreshData();
  }

  async function testAction(kind: string, val: string) {
    try {
      const msg = await api.testMappedAction(kind, val);
      statusMessage = `Test triggered: ${msg}`;
    } catch (e) {
      statusMessage = `Test failed: ${e}`;
    }
  }
</script>

<div class="page-container">
  <!-- Page Header -->
  <div class="card">
    <div class="row-between">
      <div class="col" style="gap: 4px;">
        <div class="row" style="gap: 8px;">
          <Icon name="keyboard" size={20} />
          <h2>Special Keys & Button Studio</h2>
        </div>
        <p class="subtext">
          Diagnose physical button hardware paths (evdev, ACPI, WMI, kernel drivers) and store custom button actions. Verification is manual: nothing runs in the background and no keystrokes are logged.
        </p>
      </div>

      <button
        class="btn btn-primary"
        disabled={discovering}
        onclick={runDiscovery}
      >
        <Icon name="keyboard" size={14} />
        {discovering ? "Listening — Press Button Now (6s)..." : "Capture Physical Button Press"}
      </button>
    </div>

    {#if discovering}
      <div class="banner banner-warning" style="margin-top: 14px;">
        <div class="row">
          <Icon name="refresh" size={16} class="spin" />
          <span>Press any button on your laptop (side volume, F12 calendar, privacy toggle, call buttons) to trace kernel events.</span>
        </div>
      </div>
    {/if}

    {#if discovery}
      <div class="card-inset col" style="gap: 6px; margin-top: 14px;">
        <div class="row-between">
          <strong>{discovery.summary}</strong>
          <span class="badge {discovery.captured ? 'badge-ok' : 'badge-warn'}">{discovery.method}</span>
        </div>
        <div class="subtext">{discovery.actionable_next_step}</div>
        {#if discovery.events.length > 0}
          <div class="row" style="gap: 6px; margin-top: 4px;">
            {#each discovery.events as ev}
              <span class="badge badge-ok mono">
                {ev.device_name} → {ev.keycode_name} {ev.scancode_hex ? `[scancode: ${ev.scancode_hex}]` : ''}
              </span>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  {#if statusMessage}
    <div class="banner banner-success">
      <div class="row">
        <Icon name="check" size={16} />
        <span>{statusMessage}</span>
      </div>
    </div>
  {/if}

  {#if repairMessage}
    <div class="banner banner-warning">
      <div class="row">
        <Icon name="alert" size={16} />
        <span>{repairMessage}</span>
      </div>
    </div>
  {/if}

  <!-- Quick Hardware Button Selector -->
  <div class="card col" style="gap: 12px;">
    <h3>Inspect Common Laptop Function Buttons</h3>
    <div class="grid-4">
      {#each presetButtons as btn}
        <button
          class="card-inset col card-interactive"
          style="gap: 4px; text-align: left; border-color: {selectedButton.id === btn.id ? 'var(--border-focus)' : 'var(--border)'}; background: {selectedButton.id === btn.id ? 'var(--bg-elevated)' : 'var(--bg-inset)'};"
          onclick={() => selectButton(btn)}
        >
          <strong>{btn.label}</strong>
          <span class="mono subtext" style="font-size: 11px;">{btn.defaultKeycode}</span>
        </button>
      {/each}
    </div>
  </div>

  <div class="grid-2">
    <!-- Left Column: Driver & Event Chain Diagnosis -->
    <div class="card col" style="gap: 14px;">
      <div class="row-between">
        <h3>Driver & Event Path: {selectedButton.label}</h3>
        {#if diagnosis}
          <span class="badge {diagnosis.healthy ? 'badge-ok' : 'badge-warn'}">
            {diagnosis.healthy ? "Driver Ready" : "Fault Detected"}
          </span>
        {/if}
      </div>

      {#if diagnosis}
        <div class="subtext">{diagnosis.problem_summary}</div>

        {#if diagnosis.hardware_gap_explanation}
          <div class="banner banner-warning">
            <span class="subtext">{diagnosis.hardware_gap_explanation}</span>
          </div>
        {/if}

        {#if diagnosis.strategies.length > 0}
          <div class="col" style="gap: 8px;">
            <strong>Available Driver & Scancode Fixes:</strong>
            {#each diagnosis.strategies as strat, idx}
              <div class="card-inset row-between">
                <div class="col" style="gap: 2px; flex: 1;">
                  <strong>{strat.title}</strong>
                  <span class="subtext" style="font-size: 11.5px;">{strat.explanation}</span>
                </div>
                <button class="btn btn-primary btn-sm" onclick={() => applyRepairAction(idx)}>
                  Apply Fix
                </button>
              </div>
            {/each}
          </div>
        {/if}

        <!-- Technical Checks Drawer -->
        <details class="card-inset col" style="gap: 8px; cursor: pointer;">
          <summary class="row-between">
            <span style="font-size: 12px; font-weight: 500;">Hardware Input Checks ({diagnosis.steps.length})</span>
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
      {/if}
    </div>

    <!-- Right Column: Key Remapper & Action Assignment -->
    <div class="card col" style="gap: 14px;">
      <div class="row-between">
        <h3>Button Remapper</h3>
        <span class="badge badge-primary">Wayland & X11 Supported</span>
      </div>

      <div class="col" style="gap: 10px;">
        <label class="col" style="gap: 4px;">
          <span class="subtext">Button Name / Description</span>
          <input class="input" bind:value={formLabel} />
        </label>

        <div class="grid-2">
          <label class="col" style="gap: 4px;">
            <span class="subtext">Kernel Keycode</span>
            <input class="input mono" bind:value={formKeycode} />
          </label>

          <label class="col" style="gap: 4px;">
            <span class="subtext">Press Mode</span>
            <select class="select" bind:value={formTrigger}>
              <option value="single_press">Single Press (Tap)</option>
              <option value="long_press">Long Press (Hold)</option>
              <option value="double_press">Double Press (Quick Tap)</option>
            </select>
          </label>
        </div>

        {#if formTrigger === "long_press"}
          <label class="col" style="gap: 4px;">
            <span class="subtext">Hold Threshold (Milliseconds)</span>
            <input class="input" type="number" min="200" max="3000" bind:value={formHoldMs} />
          </label>
        {/if}

        <div class="grid-2">
          <label class="col" style="gap: 4px;">
            <span class="subtext">Action Type</span>
            <select class="select" bind:value={formActionKind}>
              <option value="system_action">System Action</option>
              <option value="launch_app">Launch Application</option>
              <option value="restore_key">Restore Original Key</option>
            </select>
          </label>

          <label class="col" style="gap: 4px;">
            <span class="subtext">Assigned Action</span>
            {#if formActionKind === "system_action"}
              <select class="select" bind:value={formActionValue}>
                <option value="volume_up">Volume Up (+5%)</option>
                <option value="volume_down">Volume Down (−5%)</option>
                <option value="volume_mute_toggle">Toggle Sound Mute</option>
                <option value="mic_mute_toggle">Toggle Microphone Mute</option>
                <option value="open_calendar">Launch Calendar</option>
                <option value="lock_screen">Lock Screen</option>
                <option value="switch_display">Switch Display Mode</option>
                <option value="privacy_screen_toggle">Toggle Hardware Privacy Screen</option>
              </select>
            {:else}
              <input class="input mono" bind:value={formActionValue} placeholder="e.g. gnome-calendar" />
            {/if}
          </label>
        </div>
      </div>

      <div class="row" style="gap: 8px;">
        <button class="btn btn-primary" onclick={saveMapping}>
          Save Mapping
        </button>
        <button class="btn" onclick={() => testAction(formActionKind, formActionValue)}>
          Test Action Now
        </button>
      </div>

      {#if conflicts.length > 0}
        <div class="banner banner-warning">
          <span>{conflicts[0].reason}</span>
        </div>
      {/if}

      <!-- Configured Mappings Table -->
      <div class="col" style="gap: 6px; margin-top: 6px;">
        <div class="col" style="gap: 2px;">
          <span class="subtext" style="font-weight: 600;">SAVED RULES ({mappings.length})</span>
          <span class="subtext" style="font-size: 11px;">
            Stored in the local database. Automatic replay at login needs the remap daemon, which is
            not implemented yet — until then use “Test” to run an action on demand.
          </span>
        </div>
        {#if mappings.length === 0}
          <div class="card-inset subtext" style="text-align: center; padding: 16px;">
            No custom remappings saved yet. Default hardware behavior is active.
          </div>
        {:else}
          {#each mappings as m}
            <div class="card-inset row-between" style="padding: 10px 14px;">
              <div class="col" style="gap: 2px;">
                <strong>{m.button_label}</strong>
                <span class="mono subtext" style="font-size: 11px;">
                  {m.source_keycode} ({m.trigger_mode}) → {m.action_value}
                </span>
              </div>
              <div class="row" style="gap: 6px;">
                <button class="btn btn-sm" onclick={() => testAction(m.action_kind, m.action_value)}>
                  Test
                </button>
                <button class="btn btn-danger btn-sm" onclick={() => deleteMapping(m.id)}>
                  Delete
                </button>
              </div>
            </div>
          {/each}
        {/if}
      </div>
    </div>
  </div>
</div>
