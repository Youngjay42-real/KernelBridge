# HANDOFF.md

## What Was Built
- Universal product rule: design for any supported Linux laptop, profile the current machine at runtime, and treat all named laptop models as reference fixtures or narrowly matched repair recipes—not as KernelBridge's overall scope.
- Full Rust Cargo workspace (`kb-core`, `kb-input`, `kb-audio`, `kb-hardware`, `kb-registry`, `kb-repair-service`) + Tauri v2 + Svelte 5 desktop application (`apps/desktop`) with system tray support.
- Real Linux diagnostic & transactional repair engine (SQLite transaction history + backup snapshots + rollback).
- Phase 1 Special Key Repair Engine & Special Keys Studio UI.
- Phase 2 Audio Repair Engine, Live PCM Microphone Test, Left/Right/Stereo Chime Test, & Per-Application Mixer.
- Phase 3–5 Foundations (Biometrics, DRM Privacy Screen, Extended Modules, Kernel Regression Detection, Ed25519 Signed Registry, Polkit Policy).
- Wi-Fi Link Health Engine: live `iw`/`ethtool`/station-counter probing, local-gateway ICMP checks, `journalctl` driver-error signatures, SQLite snapshots keyed by kernel + driver, conservative cross-kernel comparison, and evidence-gated `iwlwifi` workarounds with the Wi-Fi Link Health card in the Hardware Hub.
- High-contrast workstation UI refresh with persistent dark/light themes, simplified repair navigation, and an About page linking safely to `https://github.com/Youngjay42-real` through a URL-scoped Tauri opener capability. Svelte check, Vite build, Rust check, and native launch passed on 2026-12-12; automated screenshot capture was denied by GNOME.

## Release Packaging Incident (2026-12-12)
- `v0.1.0` packages were published from bundle artifacts built at 08:26, before the green UI was finalized at 18:13. The installed app showed the old blue interface (`index-BJ0mKtgI.css`), while the repository and screenshots showed the correct UI (`index-cVomMSt9.css`).
- `v0.1.1` was rebuilt from current source with `./scripts/build-packages.sh`. Before publishing any future release, verify the embedded frontend hashes inside the `.deb`, `.rpm`, and `.AppImage` match `apps/desktop/dist/index.html`, and never upload an existing `target/release/bundle/` artifact without rebuilding it.

## Kernel Bridge 1.0 Tranche (2026-12-15)
- Backend: `kb-core/smart_repair.rs` (ranking + evidence/rank-basis text), `kb-core/db.rs` subsystem locks with stale-PID reclaim, `apps/desktop/src-tauri/src/smart.rs` (`plan_smart_repairs`, `execute_smart_repairs`), expanded `AutomatedScanReport` (`diagnostics`, `smart_candidates`, `scanned_at`), honest verification defaults in `orchestrator.rs`.
- Frontend: graphite/orange token set in `app.css`; new `App.svelte` shell; `SmartRepair.svelte`; `HardwareLaboratory.svelte`; focused `initialTab`/`initialCategory` props on `AudioWorkshop.svelte`, `focus` on `HardwareHub.svelte` and `SystemHub.svelte`; honesty fixes across `Overview`, `GuidedTroubleshooter`, `SystemHub`, `SpecialKeysStudio`, `About`.
- Typed API surface: `SmartRepairCandidate`, `SmartRepairPlan`, `SmartRepairBatchResult`, `SmartRepairItemResult`, `Subsystem`, `CommunityMatch`, `RepairProgressEvent` in `types.ts`, with `planSmartRepairs` / `executeSmartRepairs` in `api.ts`.
- Not done yet: signed-bundle loading and enforcement, `--remap-daemon`, custom window controls, live physical re-test of the new Smart Repair batch on the reference laptop.
- **Apply-path fix (2026-12-15):** Smart Repair never actually applied anything because the batch was gated on `window.confirm()`, which Tauri's WebKitGTK webview does not render (it answers "cancelled" with no dialog). `SmartRepair.svelte` and `HardwareHub.svelte` now confirm in-page; `plan_smart_repairs` runs in `tokio::task::spawn_blocking`; `kb-core` has a serde round-trip test for the candidate payload the UI echoes back. Never use `window.alert/confirm/prompt` in this app.
- **Progress + navigation fixes (2026-12-15):** the backend now emits `smart-plan-progress` (one event per inspected subsystem, plus ranking) and `smart-batch-progress` (before/after each repair), rendered by `SmartRepair.svelte` as stage text plus a determinate bar (indeterminate before the first event). "Review in Smart Repair" in the Hardware Laboratory passes the category to `SmartRepair` via `initialCategory`, so the workspace opens focused and says `N of M candidates`. `<svelte:boundary>` in `App.svelte` converts a throwing view into a visible error card with retry/back instead of leaving the previous page on screen. The UI was verified in a Chromium harness with a stubbed Tauri IPC bridge; see `HARDWARE_TESTS.md`.

## Next Immediate Steps for Continuing Agent
1. Install `kernelbridge-repaird` (`target/release/kernelbridge-repaird`) to `/usr/lib/kernelbridge/kernelbridge-repaird` and `packaging/polkit/org.youngtechsperts.kernelbridge.policy` to `/usr/share/polkit-1/actions/` on test machines when testing privileged Polkit repairs.
2. Add the `--remap-daemon <config_path>` binary entrypoint (using `evdev::uinput::VirtualDeviceBuilder` + `RemapDaemonRunner`) so `kernelbridge-remap.service` runs long-press / double-press / chord interception in the background across Wayland & X11.
3. Run physical button press tests on the HP EliteBook x360 1030 G3 (Side Volume Up/Down after `intel_hid.enable_5_button_array=1`, F12 Calendar, F10/F11 Call/Hang-up, F2 Privacy) and record exact scancodes and outcomes in `HARDWARE_TESTS.md`.
4. Test Conexant CX11970 (`0x14f120d0`) microphone & headset jack repairs live and expand `kb-audio` with HDA pin-retask patch generation if needed.
