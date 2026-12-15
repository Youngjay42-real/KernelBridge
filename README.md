<div align="center">

<img src="docs/icon.png" alt="KernelBridge icon" width="96" />

# KernelBridge

**Making Linux hardware work, one click at a time.**

KernelBridge is a free, open-source Linux hardware repair engine. It profiles the laptop in front of it, finds broken hardware paths, and applies matching, reversible repairs through Linux-native interfaces — special keys, audio, privacy screens, fingerprint readers, cameras, radios, and more.

[![Latest release](https://img.shields.io/github/v/release/Youngjay42-real/KernelBridge?style=for-the-badge&logo=github&label=release)](https://github.com/Youngjay42-real/KernelBridge/releases/latest)
[![Total downloads](https://img.shields.io/github/downloads/Youngjay42-real/KernelBridge/total?style=for-the-badge&logo=github&label=total%20downloads)](https://github.com/Youngjay42-real/KernelBridge/releases)
[![Latest release downloads](https://img.shields.io/github/downloads/Youngjay42-real/KernelBridge/latest/total?style=for-the-badge&logo=github&label=latest%20release)](https://github.com/Youngjay42-real/KernelBridge/releases/latest)

[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-3da639?style=for-the-badge)](LICENSE)
[![Platform: Linux](https://img.shields.io/badge/platform-Linux-FCC624?style=for-the-badge&logo=linux&logoColor=black)](#supported-systems)
[![Rust](https://img.shields.io/badge/Rust-2021-000000?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-v2-24C8DB?style=for-the-badge&logo=tauri)](https://tauri.app/)
[![Svelte](https://img.shields.io/badge/Svelte-5-FF3E00?style=for-the-badge&logo=svelte)](https://svelte.dev/)

[Download](#download) · [Screenshots](#screenshots) · [How it works](#how-it-works) · [Build from source](#build-from-source) · [Report a bug](https://github.com/Youngjay42-real/KernelBridge/issues)

</div>

<p align="center">
  <img src="docs/screenshots/guided-repair.png" alt="KernelBridge Guided Hardware Troubleshooter showing microphone diagnosis and verified repair actions" width="920" />
</p>

> **The product is the repair, not the report.** KernelBridge is not a system-information dashboard. Diagnosis must lead to a concrete fix, a verification step, or an honest hardware gap.

---

## Download

**Latest release: [v0.2.0](https://github.com/Youngjay42-real/KernelBridge/releases/latest)** · Linux x86_64

| Package | Best for | Download |
|---|---|---|
| **AppImage** | Any x86_64 Linux distribution | [KernelBridge_0.2.0_amd64.AppImage](https://github.com/Youngjay42-real/KernelBridge/releases/latest/download/KernelBridge_0.2.0_amd64.AppImage) |
| **Debian / Ubuntu** | Ubuntu, Debian, Linux Mint, Pop!_OS, Zorin | [KernelBridge_0.2.0_amd64.deb](https://github.com/Youngjay42-real/KernelBridge/releases/latest/download/KernelBridge_0.2.0_amd64.deb) |
| **Fedora / RHEL** | Fedora, RHEL, CentOS Stream, openSUSE | [KernelBridge-0.2.0-1.x86_64.rpm](https://github.com/Youngjay42-real/KernelBridge/releases/latest/download/KernelBridge-0.2.0-1.x86_64.rpm) |
| **Checksums** | Verify your download | [SHA256SUMS.txt](https://github.com/Youngjay42-real/KernelBridge/releases/latest/download/SHA256SUMS.txt) |

Every package includes the **`kernelbridge-repaird`** privileged helper and its Polkit policy. The desktop app itself always runs as your normal user.

### Install

```bash
# AppImage — universal
chmod +x KernelBridge_0.2.0_amd64.AppImage
./KernelBridge_0.2.0_amd64.AppImage

# If your system does not have FUSE:
./KernelBridge_0.2.0_amd64.AppImage --appimage-extract-and-run

# Debian / Ubuntu
sudo apt install ./KernelBridge_0.2.0_amd64.deb

# Fedora / RHEL
sudo dnf install ./KernelBridge-0.2.0-1.x86_64.rpm
```

Verify a download:

```bash
sha256sum -c SHA256SUMS.txt
```

Browse the full version history and per-asset download counts on the **[Releases page](https://github.com/Youngjay42-real/KernelBridge/releases)**.

---

## What KernelBridge repairs

### ⌨️ Special keys and physical buttons
The flagship **Special Key Repair Engine** diagnoses the full input path — evdev capabilities, ACPI/WMI interfaces, and `intel_hid` / `intel_vbtn` / `hp_wmi` driver parameters — then repairs the real cause.

- Side volume rockers, F-key rows, calendar/call controls, privacy-screen keys, mic mute, brightness, and media buttons
- Live physical-button capture through `/dev/input/event*`, directly or via the Polkit-gated repair daemon
- Remap rules with `single_press`, `long_press`, `double_press`, and `chord` triggers (stored locally; automatic replay at login needs the queued `--remap-daemon`)
- Desktop shortcut adapters for **Hyprland, Sway, GNOME, and X11**
- udev `hwdb` scancode rules and a `systemd --user` unit draft, written but deliberately not enabled until the daemon exists
- Conflict detection and SQLite-backed profiles

### 🔊 Audio repair and mixer
- ALSA mixer, HDA codec, and phantom-jack inspection (`/proc/asound`)
- PipeWire / WirePlumber profile, port, and stale-default-sink repair
- Real PCM microphone verification with RMS and peak dBFS — not just “the device is listed”
- Left / right / stereo speaker test chimes for physical channel confirmation
- Per-application and per-endpoint volume, mute, and default-device controls
- Conexant CX11970 quirk strategies for HP laptops

### 🛡️ Privacy, biometrics, and peripherals
- **Hardware privacy screen** via DRM `privacy_screen_sw_state` — never faked with backlight dimming
- **Fingerprint readers** through `fprintd`, including honest detection of unsupported sensors such as Validity `138a:00ab` that need `open-fprintd` + `python-validity`
- **Infrared vs RGB camera detection** for Howdy and local facial authentication
- Wi-Fi, Bluetooth, keyboard backlight, suspend (`mem_sleep`), and IIO sensor repairs
- Kernel-update regression checks against recorded hardware snapshots

### 📶 Wi-Fi link health and kernel-regression checks
- Live link probe: driver and firmware, band, signal, negotiated TX/RX rates, and station retry, failed, and beacon counters measured as **deltas over a 2-second window** — cumulative counters are never reported as rates
- Four ICMP pings to the **local gateway** for loss and latency; this is not an internet speed test, and negotiated PHY rates are never presented as throughput
- Kernel-log error signatures from `journalctl -k`, which still works when `kernel.dmesg_restrict=1` blocks `dmesg`
- SQLite snapshots keyed by kernel release and driver, compared only like-for-like across kernels: `stable`, `improved`, `degraded`, `mixed`, or `insufficient history`
- Signal strength alone is never treated as proof of a kernel regression; weak signal is reported as an RF/antenna gap
- Evidence-gated `iwlwifi` repairs: power saving (`iwlmvm power_scheme=1`), Bluetooth coexistence (`bt_coex_active=0`) on 2.4 GHz, and `11n_disable=1` only as a documented last resort
- Every modprobe change is backed up, Polkit-gated, and verified on disk before a reboot is requested

### 🌐 Community repair intelligence
- Declarative repair definitions whose operations are typed and allow-listed — never shell scripts
- Hardware matching by manufacturer, model, codec, USB ID, distro, or minimum kernel
- Sanitized compatibility export so a fix can help the next laptop, with verification asserted by you rather than pre-ticked
- Model-specific recipes never leak onto unrelated machines
- An Ed25519 verifier and bundle format ship in `kb-registry`, but only built-in recipes are loaded today; no signature check is claimed for them

### 🧠 Smart Repair and the Hardware Laboratory
Kernel Bridge 1.0 adds one ranked plan across every subsystem the engine can inspect.

- Candidates ranked by risk → restart requirement → authorization need → connectivity risk, never by a fabricated confidence score
- Every candidate shows the problem, likely cause, diagnostic evidence, rank basis, side effects and how it will be verified
- Batch apply runs through the same transactional, Polkit-gated path as guided repair: backed up, applied, verified, rolled back per item
- A per-subsystem lock prevents two repairs from mutating the same device at once; a busy subsystem is skipped, not half-applied
- Results distinguish applied-and-verified, applied-with-restart-pending, applied-but-unverified, failed-and-rolled-back, and skipped
- The Hardware Laboratory exposes every real diagnostic layer, including detection, driver/service state and functional checks, and separates hardware limitations from repairable faults

---

## Screenshots

| Repair overview | Special keys studio |
|---|---|
| ![Repair overview](docs/screenshots/overview.png) | ![Special keys studio](docs/screenshots/special-keys.png) |

| Audio mixer | Privacy and devices |
|---|---|
| ![Audio mixer](docs/screenshots/audio-mixer.png) | ![Privacy and devices](docs/screenshots/hardware.png) |

<p align="center">
  <img src="docs/screenshots/about.png" alt="KernelBridge About page describing the project principles" width="920" />
</p>

Screenshots show the KernelBridge UI with diagnostic data from the reference **HP EliteBook x360 1030 G3** test machine. Bluetooth identifiers are redacted.

---

## How it works

KernelBridge separates **detection**, **decision**, and **privileged action**:

1. **Profile the machine.** DMI, `/etc/os-release`, session/desktop, package manager, sysfs, ACPI/WMI, ALSA, PipeWire, DRM, V4L2, and input capabilities are inspected at runtime.
2. **Diagnose the failing path.** Each engine walks the real hardware stack and records evidence for every check.
3. **Match a repair.** Only strategies whose hardware and software requirements match the current machine are offered. Vendor recipes are scoped, not global.
4. **Apply through a typed allowlist.** Repairs are declarative `RepairOperation` values — never arbitrary shell strings.
5. **Verify and roll back.** Files and settings are backed up, the repair runs transactionally, verification is attempted, and rollback is one click away.

### Safety model

- **No arbitrary shell execution** in repair definitions or the privileged helper
- **Typed operations** enforced inside `kernelbridge-repaird`
- **Polkit-gated privilege** — the GUI never runs as root; each privileged action is authorized
- **Automatic backups** and atomic rollback for file, module, and sysfs changes
- **No fake capabilities** — if the kernel does not expose a hardware path, KernelBridge says so
- **Signed community registry** with signature and safety validation

---

## Architecture

| Path | Responsibility |
|---|---|
| `apps/desktop/` | Tauri v2 + Svelte 5 + TypeScript desktop app, system tray, and repair workshop UI |
| `crates/kb-core/` | Machine profiling, SQLite knowledge store, declarative repair operations, kernel regression detection |
| `crates/kb-input/` | Special key engine, evdev discovery, DE adapters, remapper, udev/systemd persistence |
| `crates/kb-audio/` | ALSA / HDA / PipeWire inspection, live PCM capture tests, speaker chimes, mixer |
| `crates/kb-hardware/` | Privacy screen, fingerprint, facial recognition, Wi-Fi link health/regression probing, Bluetooth, backlight, suspend, IIO |
| `crates/kb-registry/` | Ed25519-signed community registry, hardware matching, sanitized submission builder |
| `crates/kb-repair-service/` | `kernelbridge-repaird` privileged binary with strict path/module/sysfs allowlists |
| `packaging/polkit/` | Polkit policy for the privileged helper |
| `scripts/build-packages.sh` | Multi-distro `.deb`, `.rpm`, and AppImage package builder |

### Supported systems

- **Architecture:** x86_64 Linux
- **Desktop:** Wayland or X11 (GNOME, Hyprland, Sway, and X11 shortcut adapters included)
- **Audio:** ALSA + PipeWire / WirePlumber
- **Distros:** Debian/Ubuntu, Fedora/RHEL, and any distro that can run the AppImage
- **Reference hardware:** HP EliteBook x360 1030 G3 — but KernelBridge is built to detect **any supported Linux laptop** at runtime. Model-specific repairs only appear when their match criteria pass.

---

## Build from source

### Prerequisites

**Ubuntu / Debian**

```bash
sudo apt update
sudo apt install build-essential pkg-config curl wget file \
  libgtk-3-dev libwebkit2gtk-4.1-dev libasound2-dev libdbus-1-dev \
  libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

**Fedora**

```bash
sudo dnf install gcc gcc-c++ make pkgconf-pkg-config curl wget file \
  gtk3-devel webkit2gtk4.1-devel alsa-lib-devel dbus-devel \
  openssl-devel libappindicator-gtk3-devel librsvg2-devel
```

Install Rust with [rustup](https://rustup.rs/) and Node.js 20+.

### Build the packages

```bash
git clone https://github.com/Youngjay42-real/KernelBridge.git
cd KernelBridge
npm --prefix apps/desktop install
./scripts/build-packages.sh
```

Artifacts are written to:

```text
target/release/bundle/deb/KernelBridge_0.2.0_amd64.deb
target/release/bundle/rpm/KernelBridge-0.2.0-1.x86_64.rpm
target/release/bundle/appimage/KernelBridge_0.2.0_amd64.AppImage
```

### Run in development

```bash
cd apps/desktop
npm run tauri dev
```

### Tests

```bash
cargo test --workspace
cd apps/desktop && npm run check
```

---

## Status and roadmap

The latest published release is **v0.2.0**, which ships the Phase 1 special-key engine, Phase 2 audio engine, and Phase 3–5 foundations (biometrics, privacy screen, extended hardware, signed registry, regression detection). `main` is now version **1.0.0** and is not published yet — install from the release assets above until the 1.0 packages are built and verified.

The 2.0 "Hardware Intelligence" tranche is implemented in the repository: Smart Repair ranking and batch execution, subsystem locks, honest verification defaults, the graphite/orange desktop shell, the Smart Repair workspace and the Hardware Laboratory. Release packaging for 2.0 is cut only after the packages are rebuilt and verified against the current frontend hashes.

Still in progress:

- A standalone `--remap-daemon` runtime for low-level long-press / double-press / chord interception outside desktop shortcut systems
- Guided `open-fprintd` / `python-validity` installation for Validity `138a:00ab`
- HDA pin-retasking patch generation for Conexant/Realtek phantom jacks
- A remote signed registry index with local caching
- More laptop recipes and physical hardware test reports
- Refreshed 2.0 screenshots (the current images show the 0.2.0 green theme; GNOME denies unattended capture, so they need an interactive pass)

See [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md) for the full slice-by-slice plan and [KNOWN_ISSUES.md](KNOWN_ISSUES.md) for current limitations.

---

## Contributing

KernelBridge is built for the whole Linux laptop ecosystem, not one developer's machine.

- **Add a repair:** use a typed `RepairOperation`, declare hardware match criteria, and add a test proving unrelated models do not receive it.
- **Report hardware:** include your model, distro, kernel, desktop session, and the exact diagnostic evidence. [HARDWARE_TESTS.md](HARDWARE_TESTS.md) shows the format.
- **Improve the engines:** special keys, audio, privacy, biometrics, packaging, and UI are all open.
- **Never add arbitrary shell strings** to repair definitions or `kernelbridge-repaird`. Extend the typed operation set instead.

Read [AGENTS.md](AGENTS.md) before working on the codebase. Security-sensitive findings should be reported privately through the [maintainer's GitHub profile](https://github.com/Youngjay42-real) rather than posted with exploit details.

---

## About the project

KernelBridge is developed by **YoungTechsperts**, independent Linux hardware tooling made in Zambia.

It exists because Linux laptops are repairable, but the knowledge needed to repair them is scattered across kernel parameters, udev rules, codec quirks, and forum threads. KernelBridge turns that knowledge into a safe, reversible, machine-aware workshop.

- **Free and open source** under GPL-3.0-or-later
- **Community-driven** — signed fixes, sanitized hardware reports, no vendor lock-in
- **Honest by design** — a hardware gap is reported as a gap, never disguised as a repair

If KernelBridge helped you fix a laptop, give the repository a ⭐ and share the repair evidence so the next machine can benefit.

---

<div align="center">

**YoungTechsperts** · [github.com/Youngjay42-real](https://github.com/Youngjay42-real)

Licensed under [GPL-3.0-or-later](LICENSE).

</div>
