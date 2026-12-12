# KNOWN_ISSUES.md

1. **Unprivileged `/dev/input/event*` Access:**
   - On Ubuntu 26.04 (and most Linux distros), `/dev/input/event*` is `0660 root:input`. Unprivileged GUI processes cannot read raw evdev/scancode events directly unless `kernelbridge-repaird` is installed/invoked via `pkexec` with `packaging/polkit/org.youngtechsperts.kernelbridge.policy`.
2. **Validity `138a:00ab` Fingerprint Sensor (HP EliteBook x360 1030 G3):**
   - Upstream `libfprint` / `fprintd` does not support `138a:00ab` out of the box. Requires `open-fprintd` + `python-validity` with TLS pairing. KernelBridge accurately reports this gap rather than falsely claiming `fprintd` suffices.
3. **HP Sure View Privacy Screen (`privacy_screen_sw_state`):**
   - Kernel `7.0.0-44-generic` on HP EliteBook x360 1030 G3 does not expose a DRM `privacy_screen_sw_state` sysfs attribute on `card1-eDP-1`. Software toggle is disabled when absent rather than faking backlight dimming.
4. **`--remap-daemon` Runtime Loop:**
   - `export_remap_rules_and_service()` writes `remap-rules.json` and `kernelbridge-remap.service`, and `RemapDaemonRunner` implements the single/long/double-press state machine, while the standalone `uinput` background event-loop binary entrypoint (`--remap-daemon` CLI arg handling in `apps/desktop/src-tauri` or a dedicated `kb-remapd` binary) is queued for immediate follow-up in `HANDOFF.md`.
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
