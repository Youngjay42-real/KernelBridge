# AGENTS.md — KernelBridge Coding Agent Guide

## Mission
KernelBridge is a free, open-source Linux desktop hardware repair engine developed by **YoungTechsperts**.
**The product is the repair, not the report.** Never turn this into a system info viewer or placeholder dashboard.
KernelBridge targets **any supported Linux laptop**, not one developer machine. Treat named laptops as reference-test fixtures only; detect the current machine at runtime and offer a model-specific repair only when its hardware match criteria pass.

## Workspace Layout
- `crates/kb-core/` — Machine profiling (`sysfs`, DMI, `/etc/os-release`, session/DE/package manager detection), SQLite `KnowledgeStore`, declarative `RepairOperation` types, `kernelbridge-repaird` Polkit client, and kernel regression detection.
- `crates/kb-input/` — Phase 1 flagship Special Key Repair Engine: `/sys/class/input` capability bitmap decoding, ACPI/WMI/HID driver parameter checks (`intel_hid`, `intel_vbtn`, `hp_wmi`), live `evdev` discovery (direct or via `kernelbridge-repaird`), DE shortcut adapters (Hyprland, Sway, GNOME, X11), and reboot-persistent remapper (`single_press`, `long_press`, `double_press`, `chord`).
- `crates/kb-audio/` — Phase 2 Audio Repair Engine: ALSA mixer/codec/phantom-jack inspection (`alsa` crate + `/proc/asound`), PipeWire/WirePlumber inspection (`pactl`/`wpctl`), real PCM microphone capture signal verification (`sample_microphone_live`), stereo L/R speaker test chime (`play_speaker_test_tone`), and per-app audio mixer.
- `crates/kb-hardware/` — Phase 3 & 4 hardware repair engines: DRM hardware privacy screen (`privacy_screen_sw_state`, never faked with dimming), Fingerprint (`fprintd` + Validity `138a:00ab` `open-fprintd` detection), Facial Recognition (V4L2 IR vs RGB honesty + Howdy), Wi-Fi, Bluetooth, keyboard backlight, `mem_sleep`, and IIO sensors.
- `crates/kb-registry/` — Ed25519-signed declarative community repair registry, hardware matching, and sanitized compatibility submission builder.
- `crates/kb-repair-service/` — Narrowly scoped privileged binary `kernelbridge-repaird` (`--stdin-json`) invoked via `pkexec` with Polkit policy `packaging/polkit/org.youngtechsperts.kernelbridge.policy`.
- `apps/desktop/` — Tauri v2 + Svelte 5 + TypeScript + custom CSS "Modern Hardware Repair Workshop" desktop app & system tray mixer.

## Guardrails for Future Agents
1. **Never execute arbitrary shell strings** in repair definitions or `kernelbridge-repaird`. Add typed variants to `RepairOperation` and enforce allowlists inside `crates/kb-repair-service/src/main.rs`.
2. **Never run the GUI as root.** All privileged actions go through `kernelbridge-repaird` + Polkit.
3. **Never fake repairs or hardware capabilities.** Do not substitute screen dimming for Sure View privacy screens, do not mark a mic working just because it lists in PipeWire, and do not pretend `fprintd` alone drives `138a:00ab`.
4. **Update continuity docs** (`PROJECT_STATE.md`, `HARDWARE_TESTS.md`, `KNOWN_ISSUES.md`, `HANDOFF.md`) whenever tests or physical hardware repairs run.
5. **Never publish stale binaries.** Run `./scripts/build-packages.sh` immediately before a release, then run `./scripts/verify-release-assets.sh` and confirm the `.deb`, `.rpm`, and `.AppImage` embed the hashes referenced by `apps/desktop/dist/index.html`. Existing files in `target/release/bundle/` are not proof that the current source was built.
