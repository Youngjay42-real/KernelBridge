<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";

  const githubUrl = "https://github.com/Youngjay42-real";
  let linkError = $state("");
  let appVersion = $state("");

  onMount(() => {
    getVersion()
      .then((v) => (appVersion = v))
      .catch(() => (appVersion = ""));
  });

  async function openGithub(event: MouseEvent) {
    event.preventDefault();
    linkError = "";
    try {
      await openUrl(githubUrl);
    } catch (error) {
      linkError = `Could not open the browser: ${String(error)}`;
    }
  }
</script>

<div class="page-container about-page">
  <section class="about-hero">
    <div class="about-mark" aria-hidden="true">KB</div>
    <div class="about-intro">
      <span class="section-label">Free and open source</span>
      <h1>Linux hardware should be repairable.</h1>
      <p>
        KernelBridge is built for any supported Linux laptop. It detects the machine in front
        of it, finds broken hardware paths, and applies only matching, reversible repairs through
        Linux-native interfaces. It is a repair workshop—not a system-information dashboard.
      </p>
      <div class="about-actions">
        <a class="btn btn-primary btn-lg" href={githubUrl} rel="external" onclick={openGithub}>
          <Icon name="github" size={17} />
          Visit Youngjay42-real on GitHub
          <Icon name="external-link" size={14} />
        </a>
      </div>
      {#if linkError}
        <p class="link-error" role="alert">{linkError}</p>
      {/if}
    </div>
  </section>

  <section class="about-grid" aria-label="Project principles">
    <article class="principle-card">
      <span class="principle-number">01</span>
      <div>
        <h3>Repairs over reports</h3>
        <p>Diagnosis leads to a concrete fix, a verification step, or an honest hardware gap.</p>
      </div>
    </article>
    <article class="principle-card">
      <span class="principle-number">02</span>
      <div>
        <h3>Safe by design</h3>
        <p>Privileged work is typed, allowlisted, Polkit-gated, and designed to roll back.</p>
      </div>
    </article>
    <article class="principle-card">
      <span class="principle-number">03</span>
      <div>
        <h3>No fake capabilities</h3>
        <p>KernelBridge never claims a repair succeeded until the real device path proves it.</p>
      </div>
    </article>
  </section>

  <section class="about-details card">
    <div>
      <span class="section-label">Built by</span>
      <h2>YoungTechsperts</h2>
      <p class="subtext">Independent Linux hardware repair tooling made in Zambia.</p>
    </div>
    <dl class="project-facts">
      <div><dt>Version</dt><dd class="mono">{appVersion ? `v${appVersion}` : "—"}</dd></div>
      <div><dt>License</dt><dd>GPL-3.0</dd></div>
      <div><dt>Desktop</dt><dd>Tauri + Svelte</dd></div>
      <div><dt>Core</dt><dd>Rust</dd></div>
    </dl>
  </section>
</div>
