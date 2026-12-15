# KNOWN_ISSUES.md

1. **Unprivileged `/dev/input/event*` Access:**
   - On Ubuntu 26.04 (and most Linux distros), `/dev/input/event*` is `0660 root:input`. Unprivileged GUI processes cannot read raw evdev/scancode events directly unless `kernelbridge-repaird` is installed/invoked via `pkexec` with `packaging/polkit/org.youngtechsperts.kernelbridge.policy`.
2. **Validity `138a:00ab` Fingerprint Sensor (HP EliteBook x360 1030 G3):**
   - Upstream `libfprint` / `fprintd` does not support `138a:00ab` out of the box. Requires `open-fprintd` + `python-validity` with TLS pairing. KernelBridge accurately reports this gap rather than falsely claiming `fprintd` suffices.
3. **HP Sure View Privacy Screen (`privacy_screen_sw_state`):**
   - Kernel `7.0.0-44-generic` on HP EliteBook x360 1030 G3 does not expose a DRM `privacy_screen_sw_state` sysfs attribute on `card1-eDP-1`. Software toggle is disabled when absent rather than faking backlight dimming.
4. **`--remap-daemon` Runtime Loop (still open, UI now says so):**
   - `export_remap_rules_and_service()` writes `remap-rules.json` and a `kernelbridge-remap.service` draft, but the unit is not enabled and the `--remap-daemon` entrypoint does not exist, so saved rules never replay automatically. The Special Keys Studio now states this explicitly and offers on-demand `Test` only. `restore_key`/`emit_key` actions return an error instead of pretending to emit a virtual key.
5. **Pre-existing Remappers on Reference Host:**
   - Reference host has `keyd` and `input-remapper` virtual devices active (`event16`, `event24`, `event25`). Any live button testing on this host should note those virtual devices in `/proc/bus/input/devices`.
6. **Automated Desktop Screenshot Access:**
   - The redesigned Tauri app launches on the reference GNOME/Wayland session, but GNOME denies unattended screenshot capture over D-Bus. Frontend type/build checks and native compilation are verified; final pixel-level review of both themes still requires an interactive desktop pass.

7. **Wi-Fi Cross-Kernel Comparison Needs Probes on Both Kernels:**
   - A kernel regression can only be inferred after a probe has been recorded on the current kernel **and** at least one other kernel with the same driver. RF conditions are not constant, so the UI asks for an A/B boot test before treating a degraded comparison as proof; signal strength alone is never classified as a regression.
8. **Wi-Fi Probe Tool Dependencies:**
   - The probe prefers `iw`, `ethtool`, `ip`, and `ping` (iputils). Without `ethtool`, the driver is read from the sysfs driver symlink and firmware version stays unknown; without a default gateway, the ICMP latency/loss step is skipped and reported as “not measured” rather than guessed.
9. **Kernel Log Access Is Not Guaranteed:**
   - With `kernel.dmesg_restrict=1`, `dmesg` is unavailable; KernelBridge reads `journalctl -k` instead. If the user cannot read the journal, the UI states that driver-error evidence is absent, not that the driver log is clean.
10. **Community recipes are compiled in, not signature-checked at runtime:**
    - `match_community_matches()` reads the built-in entry list. The Ed25519 verifier and `SignedRegistryBundle` type exist, but no signed bundle is loaded or enforced for these entries. The UI labels them as built-in and explicitly says signature verification is not wired yet.
11. **Custom title bar with in-app window controls is deferred:**
    - The 2.0 shell renders product name, workspace, version and actions in an in-app top bar, but the window still uses native decorations. Switching to `decorations: false` requires Tauri `core:window:allow-start-dragging/minimize/toggle-maximize/close` capabilities and an interactive test to guarantee the window can always be closed; shipping it untested would risk an unclosable window.
12. **No engines for touchscreen, touchpad, external display, webcam and USB dock:**
    - These categories exist in the type enum but have no diagnostic or repair implementation, so they get no page and no claim. `HardwareLaboratory` intentionally lists only the 14 categories the scan actually produces (graphics joined in 1.1.0).
13. **`window.alert` / `window.confirm` / `window.prompt` are unusable in this app (fixed 1.0.0, kept as a guardrail):**
    - WebKitGTK inside Tauri never renders a script dialog, so `window.confirm()` returns "cancelled" immediately without showing anything. Smart Repair's Apply button and the non-low-risk Wi-Fi repair confirmation were gated on it and therefore silently did nothing. Both now use in-page confirmation panels. Do not reintroduce script dialogs in `apps/desktop`; add an inline confirm instead.
14. **Smart Repair candidate IDs collided across categories (fixed 2026-12-15, kept as a guardrail):**
    - Candidate IDs were `"{strategy_id}#{index}"` with the index counted per diagnosis report. Microphone, speakers and headphones all run the same audio diagnosis, so three candidates shared e.g. `restart_pipewire_stack#0`. Svelte's keyed `{#each}` throws `each_key_duplicate` on duplicate keys, the workspace boundary showed "This workspace failed to render", and Retry/relaunch could never help because the same plan always reproduced it. IDs now include the category plus an occurrence suffix (`build_smart_candidates` in `kb-core`, covered by `candidate_ids_unique_when_categories_share_strategies`), and the keyed lists include the index as a defence so a duplicate payload can never crash a workspace again. Any new keyed list must use a key that is unique across the whole payload, not just within one item.
15. **GPU engine limits (1.1.0):**
    - The proprietary NVIDIA driver install is only offered where the package source is verifiable: Apt (concrete branch from `ubuntu-drivers`, else the `nvidia-driver` metapackage) and Fedora with RPM Fusion present (akmod-nvidia). On Arch/openSUSE the diagnosis explains the manual install instead of guessing a package. The nouveau blacklist relies on modprobe config; if nouveau is baked into the initramfs, the user must regenerate it (`update-initramfs -u`) — the strategy text says so.
    - AMD devices bound to the legacy `radeon` driver are reported with a gap explanation, never auto-switched: amdgpu on Southern/Sea Islands hardware needs generation-specific kernel parameters, and changing it blind can remove the display entirely.
    - No NVIDIA or AMD hardware exists on the reference laptop, so those paths are covered by unit tests (sysfs fixtures + fabricated facts) and the browser harness, not by a physical apply run. First apply on real NVIDIA/AMD hardware should be recorded in `HARDWARE_TESTS.md`.
