<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { getVersion } from "@tauri-apps/api/app";
  import { onMount } from "svelte";
  import About from "./components/About.svelte";
  import AudioWorkshop from "./components/AudioWorkshop.svelte";
  import GuidedTroubleshooter from "./components/GuidedTroubleshooter.svelte";
  import HardwareHub from "./components/HardwareHub.svelte";
  import HardwareLaboratory from "./components/HardwareLaboratory.svelte";
  import Icon from "./components/Icon.svelte";
  import Overview from "./components/Overview.svelte";
  import SmartRepair from "./components/SmartRepair.svelte";
  import SpecialKeysStudio from "./components/SpecialKeysStudio.svelte";
  import SystemHub from "./components/SystemHub.svelte";
  import { api } from "./lib/api";
  import type { HardwareCategory, MachineProfile } from "./lib/types";

  type View =
    | "overview"
    | "smart_repair"
    | "laboratory"
    | "assistant"
    | "special_keys"
    | "audio"
    | "hardware"
    | "system"
    | "about";

  type NavGroup = "workspace" | "hardware" | "intelligence" | "system";
  type SystemFocus = "regressions" | "community" | "history" | "export" | "packages" | null;

  const viewMeta: Record<View, { eyebrow: string; title: string }> = {
    overview: { eyebrow: "Workspace", title: "Overview" },
    smart_repair: { eyebrow: "Intelligence", title: "Smart Repair" },
    laboratory: { eyebrow: "Hardware", title: "Hardware Laboratory" },
    assistant: { eyebrow: "Workspace", title: "Guided Repair" },
    special_keys: { eyebrow: "Hardware", title: "Keyboard & Input" },
    audio: { eyebrow: "Hardware", title: "Audio & Speakers" },
    hardware: { eyebrow: "Hardware", title: "Privacy & Devices" },
    system: { eyebrow: "System", title: "History & Registry" },
    about: { eyebrow: "System", title: "About" },
  };

  let view = $state<View>("overview");
  let theme = $state<"dark" | "light">("dark");
  let profile = $state<MachineProfile | null>(null);
  let assistantCategory = $state<HardwareCategory | null>(null);
  let audioTab = $state<"tests" | "mixer">("tests");
  let audioCategory = $state<HardwareCategory | null>(null);
  let hardwareFocus = $state<HardwareCategory | null>(null);
  let smartFocus = $state<HardwareCategory | null>(null);
  let systemFocus = $state<SystemFocus>(null);
  let appVersion = $state("");
  let collapsed = $state<Record<NavGroup, boolean>>({
    workspace: false,
    hardware: false,
    intelligence: false,
    system: false,
  });

  onMount(() => {
    const savedTheme = localStorage.getItem("kernelbridge-theme");
    if (savedTheme === "light" || savedTheme === "dark") theme = savedTheme;
    document.documentElement.setAttribute("data-theme", theme);

    api.getMachineProfile().then((p) => (profile = p)).catch(() => {});
    getVersion().then((v) => (appVersion = v)).catch(() => {});
    const unlisten = listen<string>("navigate-view", (ev) => {
      if (ev.payload === "audio_mixer") {
        audioTab = "mixer";
        view = "audio";
      }
    });
    return () => {
      unlisten.then((u) => u());
    };
  });

  function toggleTheme() {
    theme = theme === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("kernelbridge-theme", theme);
  }

  function toggleGroup(group: NavGroup) {
    collapsed = { ...collapsed, [group]: !collapsed[group] };
  }

  function startTroubleshooting(cat: HardwareCategory | null) {
    assistantCategory = cat;
    view = "assistant";
  }

  function navigate(target: string) {
    if (target === "system") {
      systemFocus = null;
      view = "system";
      return;
    }
    if (target === "audio") {
      audioTab = "tests";
      audioCategory = null;
      view = "audio";
      return;
    }
    if (target === "hardware") {
      hardwareFocus = null;
      view = "hardware";
      return;
    }
    if (target === "assistant") {
      assistantCategory = null;
      view = "assistant";
      return;
    }
    if (target === "smart_repair") {
      smartFocus = null;
      view = "smart_repair";
      return;
    }
    if (
      target === "overview" ||
      target === "laboratory" ||
      target === "special_keys" ||
      target === "about"
    ) {
      view = target;
    }
  }

  function reviewRepair(category: HardwareCategory) {
    smartFocus = category;
    view = "smart_repair";
  }

  function openSystem(focus: SystemFocus) {
    systemFocus = focus;
    view = "system";
  }
</script>

<div class="app-container">
  <!-- Left Navigation Sidebar -->
  <aside class="app-sidebar">
    <div class="sidebar-header">
      <div class="brand-badge">
        <div class="brand-logo" aria-hidden="true">KB</div>
        <div>
          <div class="brand-name">KernelBridge</div>
          <div class="brand-tagline">Hardware repair engine</div>
        </div>
      </div>
    </div>

    <nav class="sidebar-nav" aria-label="Main Navigation">
      <div>
        <button
          class="nav-group-title nav-group-toggle"
          onclick={() => toggleGroup("workspace")}
          aria-expanded={!collapsed.workspace}
        >
          <span>Workspace</span>
          <Icon name={collapsed.workspace ? "chevron-right" : "chevron-down"} size={12} />
        </button>
        {#if !collapsed.workspace}
          <button class="nav-link {view === 'overview' ? 'active' : ''}" onclick={() => navigate("overview")}>
            <Icon name="overview" size={17} />
            <span>Overview</span>
          </button>
          <button class="nav-link {view === 'assistant' ? 'active' : ''}" onclick={() => startTroubleshooting(null)}>
            <Icon name="wrench" size={16} />
            <span>Guided Repair</span>
          </button>
        {/if}
      </div>

      <div>
        <button
          class="nav-group-title nav-group-toggle"
          onclick={() => toggleGroup("hardware")}
          aria-expanded={!collapsed.hardware}
        >
          <span>Hardware</span>
          <Icon name={collapsed.hardware ? "chevron-right" : "chevron-down"} size={12} />
        </button>
        {#if !collapsed.hardware}
          <button class="nav-link {view === 'laboratory' ? 'active' : ''}" onclick={() => navigate("laboratory")}>
            <Icon name="terminal" size={16} />
            <span>Hardware Laboratory</span>
          </button>
          <button class="nav-link {view === 'audio' ? 'active' : ''}" onclick={() => navigate("audio")}>
            <Icon name="speaker" size={16} />
            <span>Audio & Speakers</span>
          </button>
          <button class="nav-link {view === 'special_keys' ? 'active' : ''}" onclick={() => navigate("special_keys")}>
            <Icon name="keyboard" size={16} />
            <span>Keyboard & Input</span>
          </button>
          <button class="nav-link {view === 'hardware' ? 'active' : ''}" onclick={() => navigate("hardware")}>
            <Icon name="shield" size={16} />
            <span>Privacy & Devices</span>
          </button>
        {/if}
      </div>

      <div>
        <button
          class="nav-group-title nav-group-toggle"
          onclick={() => toggleGroup("intelligence")}
          aria-expanded={!collapsed.intelligence}
        >
          <span>Intelligence</span>
          <Icon name={collapsed.intelligence ? "chevron-right" : "chevron-down"} size={12} />
        </button>
        {#if !collapsed.intelligence}
          <button class="nav-link {view === 'smart_repair' ? 'active' : ''}" onclick={() => navigate("smart_repair")}>
            <Icon name="sparkles" size={16} />
            <span>Smart Repair</span>
          </button>
          <button class="nav-link" onclick={() => openSystem("regressions")}>
            <Icon name="history" size={16} />
            <span>Regression Detection</span>
          </button>
          <button class="nav-link" onclick={() => openSystem("community")}>
            <Icon name="github" size={16} />
            <span>Repair Repository</span>
          </button>
          <button class="nav-link" onclick={() => openSystem("history")}>
            <Icon name="undo" size={16} />
            <span>Recovery Center</span>
          </button>
        {/if}
      </div>

      <div>
        <button
          class="nav-group-title nav-group-toggle"
          onclick={() => toggleGroup("system")}
          aria-expanded={!collapsed.system}
        >
          <span>System</span>
          <Icon name={collapsed.system ? "chevron-right" : "chevron-down"} size={12} />
        </button>
        {#if !collapsed.system}
          <button class="nav-link {view === 'system' && !systemFocus ? 'active' : ''}" onclick={() => openSystem(null)}>
            <Icon name="package" size={16} />
            <span>History & Packaging</span>
          </button>
          <button class="nav-link {view === 'about' ? 'active' : ''}" onclick={() => navigate("about")}>
            <Icon name="info" size={16} />
            <span>About</span>
          </button>
        {/if}
      </div>
    </nav>

    <div class="sidebar-footer">
      {#if profile}
        <div class="machine-card">
          <span class="machine-status" aria-hidden="true"></span>
          <div class="col" style="gap: 1px;">
            <strong>{profile.manufacturer} {profile.model}</strong>
            <span class="subtext">{profile.distro_name} · {profile.kernel_release}</span>
          </div>
        </div>
      {/if}
      <div class="build-meta">
        <span>YoungTechsperts</span>
        <span class="mono">{appVersion ? `v${appVersion}` : ""} · GPL-3.0</span>
      </div>
    </div>
  </aside>

  <!-- Main Workspace -->
  <div class="app-main">
    <header class="top-navbar">
      <div class="row" style="gap: 10px;">
        <div class="brand-logo" aria-hidden="true" style="width: 24px; height: 24px; font-size: 9.5px;">KB</div>
        <div class="view-heading">
          <span class="view-eyebrow">{viewMeta[view].eyebrow}</span>
          <strong>{viewMeta[view].title}</strong>
        </div>
      </div>

      <div class="top-actions">
        {#if appVersion}
          <span class="badge mono" style="font-size: 10px;">v{appVersion}</span>
        {/if}
        <button class="icon-button" onclick={toggleTheme} title="Switch to {theme === 'dark' ? 'light' : 'dark'} theme" aria-label="Switch to {theme === 'dark' ? 'light' : 'dark'} theme">
          <Icon name={theme === "dark" ? "sun" : "moon"} size={14} />
        </button>
        <button class="btn btn-primary btn-sm" onclick={() => navigate("smart_repair")}>
          <Icon name="sparkles" size={13} />
          <span>Smart Repair</span>
        </button>
      </div>
    </header>

    <main class="content-viewport">
      <svelte:boundary>
        {#if view === "overview"}
          <Overview
            {profile}
            onNavigate={navigate}
            onStartTroubleshooting={startTroubleshooting}
          />
        {:else if view === "smart_repair"}
          <SmartRepair initialCategory={smartFocus} />
        {:else if view === "laboratory"}
          <HardwareLaboratory onNavigate={navigate} onReview={reviewRepair} />
        {:else if view === "assistant"}
          <GuidedTroubleshooter
            initialCategory={assistantCategory}
            onNavigate={navigate}
            onClose={() => navigate("overview")}
          />
        {:else if view === "special_keys"}
          <SpecialKeysStudio />
        {:else if view === "audio"}
          <AudioWorkshop initialTab={audioTab} initialCategory={audioCategory} />
        {:else if view === "hardware"}
          <HardwareHub focus={hardwareFocus} />
        {:else if view === "system"}
          <SystemHub focus={systemFocus} />
        {:else if view === "about"}
          <About />
        {/if}
        {#snippet failed(error, reset)}
          <div class="card col" style="gap: 10px;">
            <div class="row" style="gap: 8px;">
              <Icon name="alert" size={16} />
              <strong>This workspace failed to render</strong>
            </div>
            <span class="subtext">
              {error instanceof Error ? error.message : String(error)}
            </span>
            <span class="subtext">
              Nothing was repaired. Report this with the text above so it can be fixed.
            </span>
            <div class="row" style="gap: 8px;">
              <button class="btn btn-sm" onclick={() => reset()}>Retry this view</button>
              <button class="btn btn-sm" onclick={() => navigate("overview")}>Back to Overview</button>
            </div>
          </div>
        {/snippet}
      </svelte:boundary>
    </main>

    <footer class="status-bar" aria-label="Engine status">
      <div class="row" style="gap: 8px;">
        <span class="machine-status" aria-hidden="true"></span>
        <span>Repair engine ready · typed operations · auto-backup</span>
      </div>
      <div class="row" style="gap: 12px;">
        <span class="mono subtext">Runs as your user · Polkit on demand</span>
        <span class="mono subtext">SQLite registry</span>
        <span class="mono subtext">{appVersion ? `v${appVersion}` : "KernelBridge"}</span>
      </div>
    </footer>
  </div>
</div>
