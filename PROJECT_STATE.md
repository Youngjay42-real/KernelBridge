# PROJECT_STATE.md

**Last Updated:** 2026-12-12
**Developer:** YoungTechsperts

## Current Phase & Status
- **Product Scope:** KernelBridge is a machine-aware repair engine for any supported Linux laptop. The HP EliteBook x360 1030 G3 is a reference-test fixture, not the product boundary; model-specific repairs must pass runtime manufacturer/model/device/interface matching before they are shown or applied.
- **Workspace & Tauri v2 + Svelte 5 App:** Scaffolded and integrated (`Cargo.toml`, `apps/desktop`).
- **Phase 1 — Special Keys & Remapping (`kb-input`):** Implemented end-to-end (sysfs capability bitmap decoding, `intel_hid`/`intel_vbtn`/`hp_wmi` diagnostics, `evdev` button discovery via direct or `kernelbridge-repaird` Polkit capture, `udev hwdb` scancode rules, Hyprland/Sway/GNOME/X11 shortcut bindings, SQLite profile persistence, conflict detection, and `systemd --user` remap service export).
- **Phase 2 — Audio Repair & Mixer (`kb-audio`):** Implemented end-to-end (ALSA `alsa::mixer` & `/proc/asound/card*/codec#*` inspection, Conexant CX11970 phantom-jack & `snd_hda_intel` quirk strategies, PipeWire/WirePlumber profile/port/default-node repair, real PCM live mic capture RMS/peak dBFS test, Left/Right/Stereo chime playback, and per-app audio mixer + tray entry).
- **Phase 3 & 4 Foundations (`kb-hardware`):** Implemented DRM privacy screen detection/toggle, fingerprint reader diagnosis (`fprintd` + `138a:00ab` Validity detection + `fprintd-enroll`/`fprintd-verify`), V4L2 IR vs RGB facial recognition inspection, Wi-Fi/Bluetooth/Keyboard backlight/Suspend (`mem_sleep`)/IIO sensor repairs.
- **Phase 5 Foundation (`kb-registry` + `kb-core/regression`):** Implemented Ed25519 signature verification (`ed25519-dalek`), declarative safety validation, machine matching, sanitized submission export, and SQLite kernel snapshot regression detection.
- **Privileged Repair Service (`kb-repair-service`):** Implemented `kernelbridge-repaird` with path/module/sysfs/package allowlists, automatic transaction backups, atomic rollback, and Polkit policy.
- **Desktop UI Redesign (`apps/desktop`):** Redesigned into a restrained Linux workstation layout with a high-contrast dark theme, persistent light/dark preference, simplified repair-first navigation, SVG icon library (`Icon.svelte`), and a dedicated `About.svelte` page for the YoungTechsperts mission and Youngjay42-real GitHub profile. The GitHub action uses Tauri's scoped opener permission rather than navigating the repair webview.
- **Multi-Distro Packaging (`scripts/build-packages.sh` & `tauri.conf.json`):** Configured and built Debian (`.deb`), Fedora (`.rpm`), and universal Linux (`.AppImage`) bundles with `kernelbridge-repaird` and Polkit policy included, plus `ID_LIKE` distro detection and `dnf5` support.

## Latest Verification (2026-12-12)
- **v0.1.1 packaging correction:** Rebuilt all three Linux bundles from the current source after the v0.1.0 release was found to embed stale frontend assets (`index-BJ0mKtgI.css` instead of the current `index-cVomMSt9.css`). `scripts/verify-release-assets.sh` now extracts each `.deb`, `.rpm`, and `.AppImage` and asserts that all embed `index-DmfAzNar.js` / `index-cVomMSt9.css` before publishing.
- **v0.1.1 published:** Release `v0.1.1` is live, and the stale `v0.1.0` release and tag were deleted. Published `.deb` sha256 `c01a63c3…96731` and `.rpm` sha256 `cf8674bf…9b74c` match the local build artifacts exactly (verified through GitHub's asset digests). The locally installed `kernel-bridge` package is now `0.1.1`, and `/usr/bin/kernelbridge-desktop` embeds `index-DmfAzNar.js` / `index-cVomMSt9.css` — the green UI shown in the README. The AppImage is live too: sha256 `1628e28b…decc`, matching `SHA256SUMS.txt`, and all four `releases/latest/download/` links return HTTP 200.
- `cd apps/desktop && npm run check` passed with 0 errors and 0 warnings.
- `cd apps/desktop && npm run build` passed (127 modules transformed).
- `cargo check -p kernelbridge-desktop` passed with `tauri-plugin-opener` integrated.
- `cargo check -p kb-input -p kb-audio -p kb-hardware` passed after vendor-neutral diagnostic copy updates.
- `cargo test -p kb-registry` passed 2 tests, including `model_specific_repairs_do_not_leak_to_other_laptops`, which proves HP-only recipes do not appear for an unrelated Lenovo profile.
- `npm run tauri dev` compiled and launched the native desktop process. GNOME denied automated screenshot capture, so final pixel-level visual review remains a manual desktop check.
