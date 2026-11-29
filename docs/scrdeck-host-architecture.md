# `scrdeck-host` Developer Architecture Guide

This document explains how **`scrdeck-host`** works internally so new contributors can safely modify screen capture, GPU encoding, QUIC networking, USB tunneling, or the Tauri v2 desktop UI without breaking latency, RAM, or IPC guarantees.

---

## 1. Design Constraints & Invariants

Before changing code in `crates/scrdeck-host`, keep these project rules in mind (see also [GEMINI.md](../GEMINI.md) and [prd_tech_stack_scrdeck.md](./prd_tech_stack_scrdeck.md)):

1. **Lightweight Footprint**: Target `< 60 MB` host idle RAM. No Node/Electron/heavy JS frameworks in `ui/`.
2. **Dual-Channel Transport**: Never send video frames over reliable QUIC streams (head-of-line blocking destroys glass-to-glass latency). Video goes exclusively over unreliable QUIC datagrams (`send_video_chunk`), while HID input, `DisplayMode` switches, and clipboard sync use reliable ordered QUIC bi-streams.
3. **Preserve Tauri IPC Contracts**: Never rename or break existing `#[tauri::command]` names or `HostSettings` / `TelemetryMetrics` / `PairingInfo` serde schemas consumed by `ui/app.js`.
4. **Release Optimization for Pixel Loops**: `capture.rs` pixel format converters depend on Rust LLVM optimization (`--release`); always benchmark FPS/CPU in release mode.

---

## 2. Threading & Dataflow Architecture

When GUI mode runs alongside an active streaming session, responsibilities are isolated across dedicated OS/Tokio threads to keep frame latency minimal and prevent mutex contention:

```mermaid
flowchart TB
    subgraph MainThread["Main Thread (GUI Mode)"]
        TAURI["Tauri v2 Event Loop & Tray<br/>(app.rs / tray.rs)"]
        UI["ui/app.js Popover<br/>invoke() commands"]
        UI <--> TAURI
    end

    subgraph Runtime["Tokio Runtime Thread (server.rs)"]
        ACCEPT["HostServer::run()<br/>QuicServer accept + mDNS"]
        USB1["usb_tunnel::run_adb_reverse_watcher()<br/>polls `adb devices` every 2s"]
        USB2["usb_tunnel::run_usb_tcp_relay()<br/>127.0.0.1:7879 TCP <-> :7878 UDP"]
    end

    subgraph PerSession["Active Client Session (session.rs)"]
        HID["Reliable Bi-Stream Tasks<br/>InputPacket (HID / SetDisplayMode) & Clipboard"]
        PACER["Blocking Video Loop (spawn_blocking)<br/>Fixed-deadline next_tick @ 16.67ms"]
    end

    subgraph VideoPipeline["Lock-Minimal 60 FPS Video Pipeline"]
        WL["ScrDeck-WaylandCapture Thread<br/>Dual Ping-Pong wl_shm -> Direct NV12<br/>~50ns Vec swap under Mutex"]
        FFIN["ScrDeck-FfmpegIn Thread<br/>sync_channel(1) + 3-slot Arc pool"]
        FFPROC["Child: ffmpeg (h264_vaapi / nvenc / qsv)<br/>-pix_fmt nv12 -vf hwupload"]
        FFOUT["ScrDeck-FfmpegOut Thread<br/>AnnexBFrameSplitter -> latest frame queue"]
    end

    TAURI -- "Arc<RwLock<HostSettings / TelemetryMetrics>>" --> ACCEPT
    ACCEPT -->|"Handshake + Spawn"| PerSession
    PACER -->|"read_frame_auto() / WouldBlock -> encode_repeat()"| WL
    PACER -->|"Arc::clone (0-copy on repeat)"| FFIN
    FFIN -->|"stdin pipe"| FFPROC -->|"stdout Annex-B H.264"| FFOUT -->|"mpsc::Receiver"| PACER
    PACER -->|"VideoChunkPacket::split_frame() -> QUIC Datagrams"| USB2
```

---

## 3. Core Subsystems Deep Dive

### A. Capture Layer (`src/capture.rs` & `src/wayland_capture.rs`)

`ScreenStreamer` picks a capture backend based on the desktop session (`is_wayland_session()`):

1. **Linux Wayland (`WaylandCapturer`)**:
   - XWayland `scrap` reads black pixels under Wayland compositors, so ScrDeck speaks Wayland directly via `wayland-client` and `ext-image-copy-capture-v1` + `ext-output-image-capture-source-manager-v1` (supported on COSMIC, Sway, Hyprland, and other wlroots compositors).
   - **Dual Ping-Pong `ShmBuffer`s (`shm_buffers: [ShmBuffer; 2]`)**: Immediately after a captured frame finishes (`FrameEvent::Ready`), `capture_loop` destroys the finished frame object and arms `next_frame.capture()` on the *other* `/dev/shm` buffer **before** touching pixels. Compositor vblank capture therefore overlaps with pixel conversion, avoiding missed 16.67 ms vblanks.
   - **Direct SHM → NV12 Conversion**: Once `ActiveEncoder` selects a GPU FFmpeg pipeline (`prefers_nv12() == true`), `ScreenStreamer` calls `capturer.set_nv12_target(dst_w, dst_h)`. `capture_loop` converts the `/dev/shm` mmap straight into a 3.1 MB `NV12` scratch vector (via monomorphized `packed_to_nv12<IS_RGBA>`) **outside any Mutex**, then locks `SharedFrame` only for a ~50 ns pointer swap (`std::mem::swap`).
   - **Extend vs Mirror Monitor Selection**: Enumerates `wl_output` globals. `Mirror` selects index `0`; `Extend` selects index `1` if a second physical or virtual display exists (logging a warning and falling back to `0` if only one output is connected).

2. **X11 / Windows / macOS (`scrap`)**:
   - Uses `scrap::Display` / `Capturer` producing BGRA frames converted inside `FfmpegPipeEncoder::encode_bgra` or `OpenH264Encoder`.

### B. Hardware & Software Encoding (`src/encoder.rs`)

`ActiveEncoder` abstracts two implementations behind a uniform API (`encode_bgra`, `encode_nv12`, `encode_repeat`, `reconfigure`):

1. **`FfmpegPipeEncoder` (Primary GPU Path)**:
   - At startup (`probe_working_hw_backend`), probes candidate encoders in platform order by running a single-frame `lavfi` `nv12` encode (`test_backend_single_frame`):
     - Linux: `VaapiCbr` → `VaapiCqp` → `Nvenc` → `Qsv`
     - Windows: `Nvenc` → `Qsv` → `Amf`
     - macOS: `VideoToolbox`
   - **Overlapped Pipe Architecture**:
     - `ScrDeck-FfmpegIn`: Reads `Arc<Vec<u8>>` NV12 buffers from a bounded `sync_channel(1)` backed by a 3-slot `nv12_pool` (zero per-frame heap allocations in steady state).
     - `ScrDeck-FfmpegOut`: Reads raw Annex-B bytes from `ffmpeg` stdout, parses NAL boundaries via `AnnexBFrameSplitter`, flushes single-write access units immediately with `pipe_has_data(&stdout, 0)` (only waiting 1 ms for multi-write bursts `>= 60 KB`), and drains stale queued frames (`try_recv`) so output latency never lags.
   - **Zero-CPU Repeat Frames (`encode_repeat`)**: Wayland `ext-image-copy-capture-v1` only emits events on desktop damage. When a 60 Hz tick sees `WouldBlock` after initial frame capture, `capture_and_encode` calls `encode_repeat()`, which `Arc::clone`s `last_nv12` (**0 bytes copied, 0% pixel-conversion CPU**) and feeds FFmpeg via `try_send` so mobile `MediaCodec` and HUD counters hold steady at 60 FPS.

2. **`OpenH264Encoder` (Automatic CPU Fallback)**:
   - Used seamlessly if no working GPU encoder is found or if `FfmpegPipeEncoder` fails mid-session (`UsageType::ScreenContentRealTime`, `nasm`-accelerated).

#### Important Intel iHD VA-API Quirks
Do not modify these flags in `build_ffmpeg_args` without testing on Intel Gen9–Gen12 iGPU hardware (`iHD_drv_video.so`):
- **CQP fallback**: Intel iHD rejects `-rc_mode CBR` (`Driver does not support CBR RC mode`), so `VaapiCbr` probe fails and `VaapiCqp` (`-rc_mode CQP -qp <mapped>`) is selected automatically.
- **No `-aud 1`**: Intel iHD mis-packs P-frame start codes (`00 00 00 01 09 80 00 00 12 19 ...`) when `-aud 1` is passed to `h264_vaapi`, corrupting `AnnexBFrameSplitter` P-frame detection. Keep `-aud 1` omitted.
- **CPU NV12 before `hwupload`**: Feeding `bgra` + `scale_vaapi=format=nv12` fails pipeline creation (`error 12`) or saturates 1 CPU core inside `libswscale`. Always feed pre-converted `nv12` + `-vf hwupload`.

### C. Session Loop & Pacing (`src/session.rs`)

`handle_client_session` drives 4 concurrent workloads per connected mobile client:
1. **Clipboard sync** (host `ClipboardManager` ↔ mobile reliable bi-stream with SHA-256 anti-echo hash check, gated by `HostSettings.clipboard_sync_enabled`).
2. **HID & control listener** (`accept_bi` loop): Dispatches `InputPacket::MouseMove`, `MouseButton`, `MouseScroll`, `Keyboard` through `scrdeck-core`'s `EnigoInputInjector` (`spawn_blocking`? — runs inside tokio task protected by `Mutex`), and applies live `InputPacket::SetDisplayMode(mode)` directly into shared `HostSettings`.
3. **Video datagram loop**:
   - Polls `HostSettings` every 10 frames via `try_read()` (non-blocking) to switch `InputOnly` ↔ `Extend` ↔ `Mirror` or reconfigure bitrate/FPS without dropping the connection.
   - Splits encoded H.264 frames into MTU-safe `VideoChunkPacket` chunks (`<= 1100` bytes payload) and sends via `conn.send_video_chunk`, micro-pacing only keyframe bursts (`total_chunks > 16`).
   - Uses fixed-deadline `next_tick += frame_interval` sleeping (resetting only if stalled `> 3` frames) to avoid 1–2 ms loop jitter drifting below 60 FPS.

### D. USB Transport: Direct AOA & ADB Tunnel (`src/usb_aoa.rs`, `src/usb_tunnel.rs`)

ScrDeck supports Android wired USB both **without USB Debugging** and **with ADB**:
- **Direct USB AOA (`usb_aoa.rs`)**: Uses pure-Rust `nusb` to probe non-ADB mobile devices via AOA vendor control requests (`51`–`53`) and switch them into Android Open Accessory mode (`0x18D1:0x2D00` / `0x2D01`). Once attached, raw USB Bulk IN/OUT endpoints relay `[u16 BE len][QUIC UDP datagram]` directly to/from `127.0.0.1:7878`. Linux desktop `.deb` / `--system` installs ship `/usr/lib/udev/rules.d/70-scrdeck-usb.rules` (`TAG+="uaccess"`) so no `root` privileges are needed.
- **ADB Coexistence (`usb_tunnel.rs`)**: `run_adb_reverse_watcher` detects authorized ADB devices every 2 seconds, updates a shared `adb_active` flag (so `usb_aoa` never interrupts active `adb` / `flutter run` workflows), and forwards `adb -s <serial> reverse tcp:7879 tcp:7879` into `run_usb_tcp_relay`.

### E. Tauri GUI & Tray (`src/app.rs`, `src/tray.rs`, `ui/app.js`)

Closing the Tauri popover window intercepts `WindowEvent::CloseRequested` (`api.prevent_close()` + `window.hide()`) so background streaming stays alive in the system tray. All frontend-to-backend communication uses these Tauri commands:

| Command | Arguments | Returns | Notes |
| :--- | :--- | :--- | :--- |
| `get_pairing_info_cmd` | — | `PairingInfo` | Local LAN IP, port, 6-digit PIN, `scrdeck://` URI, SVG QR |
| `get_settings_cmd` | — | `HostSettings` | Current FPS, bitrate, `display_mode`, `input_only`, clipboard toggle |
| `update_settings_cmd` | `new_settings: HostSettings` | `()` | Calls `sync_mode()` before writing shared settings |
| `scan_discovered_devices_cmd` | — | `Vec<DiscoveredDeviceDto>` | Runs `DeviceBrowser` mDNS scan for ~1.2s |
| `toggle_input_only_cmd` | `enabled: bool` | `()` | Switches between `InputOnly` and `Extend` |
| `toggle_clipboard_cmd` | `enabled: bool` | `()` | Updates `clipboard_sync_enabled` |
| `get_telemetry_cmd` | — | `TelemetryMetrics` | Connected device, streaming flag, FPS, RTT ms, Mbps |

---

## 4. Testing & Packaging Workflows

### Running Tests Locally

```bash
# Full workspace unit + integration tests (GUI enabled by default)
cargo test --workspace

# Verify headless CLI compilation without GTK/WebKitGTK
cargo check -p scrdeck-host --no-default-features

# Check hardware encoder detection explicitly
cargo test -p scrdeck-host --lib encoder::tests::test_active_encoder_initializes -- --nocapture

# Validate Linux desktop launcher metadata
desktop-file-validate crates/scrdeck-host/packaging/linux/scrdeck.desktop
```

### Building Desktop Installers
- **Local Linux `.deb`**: `./crates/scrdeck-host/packaging/linux/build-deb.sh` → outputs `target/bundle/scrdeck-host_<version>_<arch>.deb`
- **Local Linux user/system install**: `./crates/scrdeck-host/packaging/linux/install.sh` (supports `--user`, `--system`, `--with-service`, `--uninstall`)
- **Cross-Platform CI (`.deb`, `.AppImage`, `.msi`, `.exe`, `.dmg`)**: Push a `v*` tag or trigger `Release ScrDeck Host` manually in GitHub Actions ([.github/workflows/release-host.yml](../.github/workflows/release-host.yml)).

---

## 5. Common Onboarding Tasks

- **Adding a new GPU encoder backend**: Add a `HwBackendKind` variant in `crates/scrdeck-host/src/encoder.rs`, configure `-pix_fmt nv12` flags in `build_ffmpeg_args`, and insert it into `probe_working_hw_backend`'s platform candidate slice. `test_backend_single_frame` will automatically validate it on startup.
- **Adding a new `HostSettings` field**: Update `HostSettings` (with `#[serde(default)]` for forward compatibility) in `src/settings.rs`, consume it cleanly via `try_read()` in `src/session.rs`, and render controls in `crates/scrdeck-host/ui/{index.html,app.js}`.
- **Updating icons**: Regenerate assets in `crates/scrdeck-host/icons/` matching `tauri.conf.json` and `packaging/linux/build-deb.sh`.
