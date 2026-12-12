# IMPLEMENTATION_PLAN.md

## Ordered Vertical Slices
1. **Phase 1 — Special Key Repair Engine (`kb-input`)**
   - [x] Sysfs input enumeration & 64-bit kernel key/switch capability decoding
   - [x] Platform driver parameter diagnosis (`intel_hid.enable_5_button_array`, `intel_vbtn`, `hp_wmi`)
   - [x] Explicit discovery capture (`evdev` direct + `kernelbridge-repaird` Polkit burst)
   - [x] `udev hwdb` scancode mapping & DE shortcut binding (Hyprland, Sway, GNOME, X11)
   - [x] Intelligent key remapper (single, long, double, chord), conflict detection, SQLite & systemd persistence
   - [ ] Live `uinput` daemon event loop (`--remap-daemon` runtime binary entrypoint) for non-DE-bound low-level chord/long-press interception
2. **Phase 2 — Audio Repair Engine (`kb-audio`)**
   - [x] ALSA card, codec, phantom jack, and mixer control inspection
   - [x] PipeWire/WirePlumber service, profile, port, and stale-default repair
   - [x] Conexant CX11970 (`0x14f120d0`) quirk strategies & rollback
   - [x] Live PCM microphone capture RMS/peak verification & Left/Right/Stereo speaker test
   - [x] Per-application & endpoint mixer + system tray navigation
   - [ ] Interactive `hdajackretask` early pin-retask firmware patch builder for Conexant/Realtek phantom jacks
3. **Phase 3 — Biometric Repair (`kb-hardware`)**
   - [x] USB sensor identification, `fprintd` checks, Validity `138a:00ab` honest compatibility gap, enrollment/verify wrappers
   - [x] V4L2 IR greyscale vs RGB webcam detection & Howdy integration check
   - [ ] Guided `open-fprintd` / `python-validity` installation & pairing workflow on supported distros
4. **Phase 4 — Extended Hardware Repairs (`kb-hardware`)**
   - [x] Real DRM privacy screen sysfs control, Wi-Fi, Bluetooth, keyboard backlight, `mem_sleep`, `iio-sensor-proxy`
   - [ ] External display multi-monitor layout repair (`wlr-randr`/`hyprctl`/`gnome-randr`/`xrandr`), touchpad palm/tap repair, USB dock power/DP alt-mode checks
5. **Phase 5 — Community Repair Intelligence (`kb-registry`)**
   - [x] Ed25519 signed bundle verification, declarative safety gate, DMI/codec matching, sanitized export
   - [ ] Remote signed index fetcher (HTTPS release manifest) & local SQLite registry cache
