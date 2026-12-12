<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import About from "./components/About.svelte";
  import AudioWorkshop from "./components/AudioWorkshop.svelte";
  import GuidedTroubleshooter from "./components/GuidedTroubleshooter.svelte";
  import HardwareHub from "./components/HardwareHub.svelte";
  import Icon from "./components/Icon.svelte";
  import Overview from "./components/Overview.svelte";
  import SpecialKeysStudio from "./components/SpecialKeysStudio.svelte";
  import SystemHub from "./components/SystemHub.svelte";
  import { api } from "./lib/api";
  import type { HardwareCategory, MachineProfile } from "./lib/types";

  type View = "overview" | "assistant" | "special_keys" | "audio" | "hardware" | "system" | "about";

  const viewMeta: Record<View, { eyebrow: string; title: string }> = {
    overview: { eyebrow: "Workshop", title: "Repair overview" },
    assistant: { eyebrow: "Guided repair", title: "Troubleshooter" },
    special_keys: { eyebrow: "Input", title: "Special keys" },
    audio: { eyebrow: "Sound", title: "Audio workshop" },
    hardware: { eyebrow: "Hardware", title: "Privacy & devices" },
    system: { eyebrow: "System", title: "History & registry" },
    about: { eyebrow: "KernelBridge", title: "About this project" },
  };

  let view = $state<View>("overview");
  let theme = $state<"dark" | "light">("dark");
  let profile = $state<MachineProfile | null>(null);
  let assistantCategory = $state<HardwareCategory | null>(null);

  onMount(() => {
    const savedTheme = localStorage.getItem("kernelbridge-theme");
    if (savedTheme === "light" || savedTheme === "dark") theme = savedTheme;
    document.documentElement.setAttribute("data-theme", theme);

    api.getMachineProfile().then((p) => (profile = p)).catch(() => {});
    const unlisten = listen<string>("navigate-view", (ev) => {
      if (ev.payload === "audio_mixer") view = "audio";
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

  function startTroubleshooting(cat: HardwareCategory | null) {
    assistantCategory = cat;
    view = "assistant";
  }

  function navigate(target: string) {
    if (target === "assistant") {
      assistantCategory = null;
      view = "assistant";
    } else if (
      target === "overview" ||
      target === "special_keys" ||
      target === "audio" ||
      target === "hardware" ||
      target === "system" ||
      target === "about"
    ) {
      view = target;
    }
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
          <div class="brand-tagline">Linux repair engine</div>
        </div>
      </div>
    </div>

    <nav class="sidebar-nav" aria-label="Main Navigation">
      <div>
        <div class="nav-group-title">Workshop</div>
        <button class="nav-link {view === 'overview' ? 'active' : ''}" onclick={() => navigate("overview")}>
          <Icon name="overview" size={17} />
          <span>Repair overview</span>
        </button>
        <button class="nav-link {view === 'assistant' ? 'active' : ''}" onclick={() => startTroubleshooting(null)}>
          <Icon name="wrench" size={16} />
          <span>Guided repair</span>
        </button>
      </div>

      <div>
        <div class="nav-group-title">Repair Engines</div>
        <button class="nav-link {view === 'special_keys' ? 'active' : ''}" onclick={() => navigate("special_keys")}>
          <Icon name="keyboard" size={16} />
          <span>Special keys</span>
        </button>
        <button class="nav-link {view === 'audio' ? 'active' : ''}" onclick={() => navigate("audio")}>
          <Icon name="speaker" size={16} />
          <span>Audio workshop</span>
        </button>
        <button class="nav-link {view === 'hardware' ? 'active' : ''}" onclick={() => navigate("hardware")}>
          <Icon name="shield" size={16} />
          <span>Privacy & devices</span>
        </button>
      </div>

      <div>
        <div class="nav-group-title">Intelligence & System</div>
        <button class="nav-link {view === 'system' ? 'active' : ''}" onclick={() => navigate("system")}>
          <Icon name="history" size={16} />
          <span>History & registry</span>
        </button>
      </div>
    </nav>

    <div class="sidebar-footer">
      <button class="about-link {view === 'about' ? 'active' : ''}" onclick={() => navigate("about")}>
        <Icon name="info" size={16} />
        <span>About KernelBridge</span>
      </button>
      <div class="build-meta">
        <span>YoungTechsperts</span>
        <span class="mono">v0.1.0 · GPL-3.0</span>
      </div>
    </div>
  </aside>

  <!-- Main Workspace -->
  <div class="app-main">
    <header class="top-navbar">
      <div class="view-heading">
        <span class="view-eyebrow">{viewMeta[view].eyebrow}</span>
        <strong>{viewMeta[view].title}</strong>
      </div>

      <div class="top-actions">
        <div class="machine-pill">
          <span class="machine-status" aria-hidden="true"></span>
          {#if profile}
            <span>{profile.manufacturer} {profile.model} · {profile.distro_id}</span>
          {:else}
            <span>Detecting this machine…</span>
          {/if}
        </div>
        <button class="icon-button" onclick={toggleTheme} title="Switch to {theme === 'dark' ? 'light' : 'dark'} theme" aria-label="Switch to {theme === 'dark' ? 'light' : 'dark'} theme">
          <Icon name={theme === "dark" ? "sun" : "moon"} size={14} />
        </button>
        <button class="btn btn-primary btn-sm" onclick={() => startTroubleshooting(null)}>
          <Icon name="wrench" size={13} />
          <span>Fix a Problem</span>
        </button>
      </div>
    </header>

    <main class="content-viewport">
      {#if view === "overview"}
        <Overview
          {profile}
          onNavigate={navigate}
          onStartTroubleshooting={startTroubleshooting}
        />
      {:else if view === "assistant"}
        <GuidedTroubleshooter
          initialCategory={assistantCategory}
          onNavigate={navigate}
          onClose={() => navigate("overview")}
        />
      {:else if view === "special_keys"}
        <SpecialKeysStudio />
      {:else if view === "audio"}
        <AudioWorkshop />
      {:else if view === "hardware"}
        <HardwareHub />
      {:else if view === "system"}
        <SystemHub />
      {:else if view === "about"}
        <About />
      {/if}
    </main>
  </div>
</div>
