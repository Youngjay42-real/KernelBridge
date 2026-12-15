# HARDWARE_TESTS.md

## Reference Testing Machine
- **Vendor / Model:** HP EliteBook x360 1030 G3 (`SKU: 5KW73US#ABA`, Board `8438`, BIOS `Q90 Ver. 01.32.00`)
- **OS / Kernel:** Ubuntu 26.04.1 LTS (`resolute`), Linux `7.0.0-44-generic` (`x86_64`)
- **Desktop Session:** `ubuntu:GNOME` on Wayland (`wayland-0`)

## Observed Hardware Baseline (2026-12-12)
1. **Input / Special Keys:**
   - `AT Translated Set 2 keyboard` (`/dev/input/event4`)
   - `Wireless hotkeys` (`HPQ6001/input0`, `/dev/input/event11`)
   - `Intel HID events` (`INT33D5:00`, `/dev/input/event12`, `intel_hid` loaded with `enable_5_button_array=N`, `enable_sw_tablet_mode=1`)
   - `Intel Virtual Buttons` (`INT33D6:00`, `/dev/input/event13`)
   - `Intel Virtual Switches` (`INT33D6:00`, `/dev/input/event14`)
   - `HP WMI hotkeys` (`wmi/input0`, `/dev/input/event18`, `hp_wmi` loaded)
   - `/dev/input/event*` permissions are `root:input` (`0660`); user `youngjay` is not in `input` group — confirming the necessity of `kernelbridge-repaird` Polkit burst capture.
2. **Audio (`Conexant CX11970`):**
   - ALSA Card 0 `HDA-Intel - HDA Intel PCH`, Codec `Conexant CX11970` (`0x14f120d0`, Subsystem `0x103c8438`) + Codec 2 `Intel Kabylake HDMI` (`0x8086280b`)
   - PipeWire 1.6.2 + WirePlumber 1.6.2 active; `Active Profile: output:analog-stereo+input:analog-stereo`
   - Observed `Headphone Phantom Jack`, `Internal Mic Phantom Jack`, `Mic Phantom Jack`, `Speaker Phantom Jack` (`availability unknown` in PipeWire)
   - Observed `Mic Boost` = `0,0`, `Capture` = `80,80` (`on`), `Capture Source` = `1`
   - Observed WirePlumber default configured sink pinned to disconnected `bluez_output.AC:12:2F:84:F7:3A`.
3. **Privacy Screen:**
   - `/sys/class/drm/card1-eDP-1` does NOT expose `privacy_screen_sw_state` or `privacy_screen_hw_state` on `7.0.0-44-generic`.
4. **Biometrics & Camera:**
   - Fingerprint USB ID `138a:00ab` (`Validity Sensors, Inc.`)
   - Camera USB ID `04ca:7078` (`Lite-On Technology Corp. HP Full-HD Camera`, `/dev/video0`..`/dev/video3`).

## Software & Hardware Verification Runs
- **2026-12-12 — Cross-model repair scoping:** `cargo test -p kb-registry` passed 2 tests. `model_specific_repairs_do_not_leak_to_other_laptops` verifies an unrelated Lenovo ThinkPad profile receives none of the built-in HP recipes, while a matching HP EliteBook x360 profile receives the scoped special-key recipes. Registry matching now also enforces declared distro and minimum-kernel criteria.
- **2026-12-12 — Dark-theme/About UI check & production build:** `cd apps/desktop && npm run check && npm run build` passed (`svelte-check`: `0` errors, `0` warnings; `vite build`: 127 modules transformed and `dist/` built cleanly). `cargo check -p kernelbridge-desktop` also passed with the scoped Tauri opener integration. The native process launched through `npm run tauri dev`; GNOME denied automated screenshot capture, so this is not a claim of completed pixel-level review.
- **2026-12-12 — Rust workspace tests (`cargo test --workspace -- --nocapture`):**
  - `kb-core`: `sqlite_roundtrip_transactions_and_mappings` passed.
  - `kb-input`: 4 unit tests passed (`decodes_real_kernel_key_bitmap`, `decodes_hp_wmi_bitmap`, `detects_duplicate_mapping_conflict`, `classifies_long_and_double_press`) + live host smoke test `live_host_special_keys_diagnosis_runs_cleanly` passed, identifying `enable_5_button_array=N` on `intel_hid` and proposing `enable_intel_hid_5_button_array`.
  - `kb-audio`: `live_host_audio_diagnosis_and_mixer_work` passed on Card 0 (`PCH`, Conexant CX11970 + Kabylake HDMI), detecting Phantom Jacks, `Mic Boost=0`, and stale Bluetooth sink configuration, and proposing `unmute_and_boost_alsa_capture` and `conexant_hda_power_save_and_quirk`.
  - `kb-registry`: `verifies_signed_registry_and_rejects_tampering` passed (Ed25519 signature + tamper rejection).
  - `kb-repair-service`: `enforces_strict_allowlists` passed + `kernelbridge-repaird --stdin-json` responded `{"ok":true,"message":"kernelbridge-repaird ready"}`.
- **2026-12-12 — UI Redesign & Multi-Distro Packaging (`./scripts/build-packages.sh`):**
  - `svelte-check`: `0` errors, `0` warnings; `vite build` succeeded.
  - `cargo test --workspace`: all unit & host smoke tests passed.
  - Built `target/release/bundle/deb/KernelBridge_0.1.0_amd64.deb` (`5.79 MiB`), `target/release/bundle/rpm/KernelBridge-0.1.0-1.x86_64.rpm` (`5.80 MiB`), and `target/release/bundle/appimage/KernelBridge_0.1.0_amd64.AppImage` (`91.06 MiB`).
  - Verified `dpkg-deb -c` includes `/usr/bin/kernelbridge-desktop`, `/usr/lib/kernelbridge/kernelbridge-repaird`, and `/usr/share/polkit-1/actions/org.youngtechsperts.kernelbridge.policy`.
- **Pending interactive physical tests (require user presence/Polkit approval):**
  - Interactive physical button press capture & repair application for Side Volume, F2 Privacy, F12 Calendar, Answer/Hang-up, External Monitor.
  - Live microphone speaking verification (`sample_mic_live`) and speaker/headset playback confirmation (`play_speaker_tone`).
- **2026-12-12 — Wi-Fi link health and cross-kernel probe:**
  - Added `crates/kb-hardware/src/wifi_health.rs` with fixture-backed parsers for `iw dev`, `iw dev <if> link`, `iw dev <if> station dump`, `ethtool -i`, `ip route`, and `ping`, plus an ignored live probe test.
  - `cargo test -p kb-hardware` passed 9 unit tests (1 live test ignored by default); `cargo test --workspace` passed all suites.
  - Deep probe on the reference host (`7.0.0-44-generic`, connected USB adapter `wlx08beac345be2`, driver `rtl8xxxu`) measured 2.4 GHz, signal `-32 dBm`, negotiated TX/RX `72.2 / 65.0 Mbit/s`, retry ratio `0.0%` over a 2-second counter window, `4/4` gateway pings to `10.50.95.223`, average `3.9 ms`, `0%` loss, health score `100/100`, verdict `healthy`.
  - The built-in Intel 8265 (`wlp108s0`, `iwlwifi`) was present but **not associated**, so it was correctly listed as an interface candidate and not scored as degraded. The probe picks the connected interface that owns the default route.
  - Baseline comparison on a fresh database returned `insufficient_history` with an honest instruction to probe on each kernel; comparison tests cover `degraded`, `stable`, `not_comparable` (driver switch), and missing-history cases.
  - Live scoping test `live_iwlwifi_repairs_match_the_active_driver` passed: the reference host has the `iwlwifi` module loaded but uses the `rtl8xxxu` USB link, so no Intel-specific strategy is offered.
  - `journalctl -k -b -o cat --since "-6 hours"` was readable on the host and returned zero matching `rtl8xxxu` error lines; `dmesg` remains restricted by `kernel.dmesg_restrict=1`, which is why the feature uses the journal.

## Software Verification — Kernel Bridge 1.0 tranche (2026-12-15)
- `cargo test --workspace`: all suites green, including `kb-core` smart-repair ranking + subsystem lock round-trip/conflict/stale-reclaim, `kb-input` remap state machine and the new `virtual_key_emit_reports_unimplemented_instead_of_pretending` test.
- `cargo check --workspace`: clean.
- `cd apps/desktop && npm run check`: 0 errors, 0 warnings.
- `cd apps/desktop && npm run build`: Vite production build succeeds.
- **Smart Repair live check (reference HP EliteBook x360 1030 G3, 2026-12-15):** an ignored smoke test (`cargo test -p kernelbridge-desktop live_machine_plan_smoke -- --ignored --nocapture`, since removed in favour of the serde round-trip test) produced a ranked plan of 15 candidates in 1.51 s across the 13 scanned categories, so planning itself works on this hardware.
- **Smart Repair Apply was broken and is fixed:** the batch apply was gated on `window.confirm()`, which is a no-op inside the Tauri webview, so clicking Apply did nothing and no transaction was ever recorded. Confirmation is now an in-page panel; `plan_smart_repairs` runs in `spawn_blocking`; `candidate_payload_round_trips_through_serde` covers the IPC payload. Applying repairs end-to-end needs one interactive run on the reference laptop and is not yet recorded here.
- **Browser harness verification (2026-12-15):** the built frontend was served from `dist/` with a stub for `window.__TAURI_INTERNALS__` (mock IPC returning a plan, a scan report and batch results) and driven in Chromium. Confirmed in a real browser: plan loads, "Hardware Laboratory → Review in Smart Repair" opens Smart Repair focused on that category, the confirmation panel appears with consequences, and batch results render as "Applied & verified" / "Applied — not verified". Planning progress showed *Inspecting Wi-Fi (8/13)* and batch progress showed *Repair 1 of 2 — Unblock the Wi-Fi radio*. This proves the frontend logic and rendering; the privileged helper path still needs the interactive hardware run below.
- **GPU engine verification (2026-12-15, 1.1.0):** the reference laptop has an Intel UHD 620 (`i915`, `card1-eDP-1` connected, `glxinfo -B` direct rendering Yes), so the real-hardware path diagnoses healthy with no strategies. The NVIDIA/AMD paths have no hardware here and are covered by unit tests in `kb-hardware/src/gpu.rs` (sysfs fixture inspection including audio-function exclusion, nouveau→install+blacklist strategies with the detected `nvidia-driver-580` package, AMD firmware strategy, radeon gap, persistenced restart) and the Chromium harness: the Privacy & Devices GPU card rendered all six diagnostic layers for a mock hybrid Intel+NVIDIA-nouveau diagnosis, and the medium-risk install strategy opened the in-page confirmation ("takes effect after a reboot") as designed. The validated branch passthrough in `map_package_name` has its own kb-core test (`nvidia_branch_names_resolve_only_as_validated_apt_packages`). First apply on physical NVIDIA/AMD hardware is still outstanding and must be recorded here when it happens.
- No new physical hardware repairs were performed in this tranche. Privacy-screen toggle, fingerprint enrolment, microphone capture and speaker chime remain verified only as far as recorded above on the HP EliteBook fixture.
