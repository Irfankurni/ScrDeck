# ScrDeck Host (`scrdeck-host`)

Lightweight desktop host daemon, CLI, and Tauri v2 tray UI for **ScrDeck** — streaming your desktop screen at up to 60–120 FPS over USB (`ADB`) or local Wi-Fi (`QUIC`), while injecting tablet touch/keyboard/stylus input and syncing clipboard bidirectionally.

> **New developer?** Read the architecture deep-dive in [docs/scrdeck-host-architecture.md](../../docs/scrdeck-host-architecture.md) for threads, zero-copy Wayland/NV12 encoding, Tauri IPC contracts, and debugging tips.

---

## Features

- **Hardware-Accelerated Screen Streaming**: Probes `h264_vaapi` (Intel/AMD Linux), `h264_nvenc`, `h264_qsv`, `h264_amf`, and `h264_videotoolbox` via `ffmpeg`, with automatic `OpenH264` CPU fallback.
- **Native Wayland & X11/DXGI/macOS Capture**: Uses pure-Rust `ext-image-copy-capture-v1` (dual ping-pong SHM + direct NV12 conversion) on COSMIC/wlroots Wayland and `scrap` on X11/Windows/macOS.
- **Display Pipeline Modes**: Dynamically switches between `Extend` (captures secondary/virtual monitor when present), `Mirror` (captures primary monitor), and `InputOnly` (stops capture & encoder for 0% video CPU load).
- **Zero-Config LAN & USB Connectivity**: Advertises via mDNS (`_scrdeck._udp.local`) on LAN and automatically runs `adb reverse tcp:7879 tcp:7879` with a local TCP-to-UDP relay when an Android device is connected via USB.
- **Lightweight Tray Lifecycle**: Tauri v2 popover (`< 60 MB` idle host RAM target); closing the window hides to the system tray (`Quit ScrDeck` exits cleanly). Supports `--headless` mode for servers or background services.

---

## System Prerequisites

### Runtime (End-User Desktop)
- **Linux**: `ffmpeg` (plus VA-API driver such as `intel-media-va-driver` / Mesa for GPU H.264), `webkit2gtk-4.1`, `libayatana-appindicator3-1` (or `libappindicator3-1`), `libxdo3`, and optional `adb` (`android-tools-adb`) for USB mode.
- **Windows / macOS**: `ffmpeg` in `PATH` recommended for GPU NVENC/QSV/AMF/VideoToolbox encoding (automatically falls back to built-in `OpenH264` if absent). WebView2 on Windows is bootstrapped automatically by the installer.

### Build from Source (Developers)
- **Rust** `1.80+` (`rustup default stable`)
- **NASM** (`nasm`) — required by `openh264` SIMD build
- **Linux build libraries**:
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
                   patchelf libasound2-dev libx11-dev libxtst-dev libxdo-dev \
                   libxcb1-dev libxcb-shm0-dev libxcb-randr0-dev \
                   ffmpeg nasm
  ```

---

## Installing on Your Desktop

### Linux — Debian / Ubuntu / Pop!_OS (`.deb` Package)
Build and install the desktop package locally (bundles `/usr/bin/scrdeck`, desktop menu entry, icons, and optional `systemd --user` service):

```bash
./crates/scrdeck-host/packaging/linux/build-deb.sh
sudo apt install ./target/bundle/scrdeck-host_0.1.0_amd64.deb
```

### Linux — Source Install Script (No `sudo` Needed)
Install directly into `~/.local/bin` and `~/.local/share/applications`:

```bash
./crates/scrdeck-host/packaging/linux/install.sh
```

Useful installer options:
- `--system`: Install into `/usr/local` (run with `sudo`)
- `--with-service`: Enable headless background daemon at login (`systemctl --user enable --now scrdeck.service`)
- `--uninstall`: Remove installed binary, launcher, icons, and user service

### Windows / macOS / AppImage (Tauri Bundler)
With [`tauri-cli`](https://v2.tauri.app/start/) installed (`cargo install tauri-cli --version ^2`):

```bash
cd crates/scrdeck-host
cargo tauri build
```

This builds platform-native installers under `target/release/bundle/`:
- **Windows**: `.msi` and NSIS `.exe` setup wizard
- **macOS**: `.dmg` and `.app` bundle
- **Linux**: `.deb` and `.AppImage`

Automated cross-platform builds are also configured in [`.github/workflows/release-host.yml`](../../.github/workflows/release-host.yml).

---

## Running & CLI Reference

GUI mode is compiled by default (`default = ["gui"]`):

```bash
# Launch Desktop GUI + Tray (recommended release build for full 60 FPS SIMD throughput)
cargo run --release --bin scrdeck

# Launch Headless CLI daemon (zero WebView overhead)
cargo run --release --bin scrdeck -- --headless --port 7878
```

### Headless Server Compilation (No GTK/WebKitGTK Needed)
```bash
cargo build --release -p scrdeck-host --no-default-features
./target/release/scrdeck --port 7878 --name "Workstation"
```

### CLI Options (`src/cli.rs`)

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--headless` | `false` | Run in headless background mode without Tauri GUI/tray |
| `-p, --port <PORT>` | `7878` | UDP port for QUIC server (USB relay listens on `port + 1`, default `7879`) |
| `-n, --name <NAME>` | `ScrDeck-<HOST>` | Host device name advertised over mDNS |
| `--clipboard-poll-ms <MS>` | `200` | Interval between local OS clipboard change checks |

---

## Directory Tour (`crates/scrdeck-host`)

| Path | Responsibility |
| :--- | :--- |
| `src/main.rs` | Entrypoint: sets Linux WebKit DMABUF workaround, parses CLI args, spawns Tokio QUIC server, starts Tauri GUI or headless loop |
| `src/cli.rs` | `clap` CLI definition (`--headless`, `--port`, `--name`, `--clipboard-poll-ms`) |
| `src/app.rs` | Tauri v2 builder, `AppState`, close-to-tray handler, and `#[tauri::command]` IPC handlers |
| `src/tray.rs` | System tray menu (`Settings`, `Pause Clipboard Sync`, `Input-Only Mode`, `Quit`) synced with `HostSettings` |
| `src/pairing.rs` | LAN IPv4 selection, 6-digit PIN generation, and `scrdeck://` SVG QR code generation |
| `src/settings.rs` | `HostSettings` (`fps`, `bitrate_kbps`, `display_mode`, `input_only`, `clipboard_sync_enabled`) |
| `src/telemetry.rs` | Thread-safe `TelemetryTracker` computing live FPS, RTT ms, Mbps bitrate, and connected peer name |
| `src/server.rs` | Binds `QuicServer`, launches `usb_tunnel` + mDNS `HostBroadcaster`, accepts peer connections |
| `src/session.rs` | Per-client session orchestration: handshake, clipboard bi-stream, HID input injection, fixed-deadline video stream loop |
| `src/capture.rs` | `ScreenStreamer` + zero-bounds-check `bgra_to_nv12` / `rgba_to_nv12` / `bgra_to_yuv420` converters |
| `src/wayland_capture.rs` | Pure-Rust Wayland `ext-image-copy-capture-v1` backend with dual ping-pong `wl_shm` buffers and direct NV12 output |
| `src/encoder.rs` | `ActiveEncoder`: `FfmpegPipeEncoder` (overlapped stdin writer, Annex-B AU splitter, zero-CPU repeat) + `OpenH264Encoder` fallback |
| `src/usb_aoa.rs` | Pure-Rust (`nusb`) Direct USB Android Open Accessory (AOA v1) switcher & bulk QUIC-datagram relay (works without USB Debugging) |
| `src/usb_tunnel.rs` | ADB USB `adb reverse` watcher + length-prefixed TCP↔UDP QUIC datagram relay (`127.0.0.1:7879 -> 127.0.0.1:7878`) |
| `ui/` | Dependency-free Tauri HTML/CSS/JS popover frontend (`index.html`, `styles.css`, `app.js`) |
| `packaging/linux/` | FreeDesktop `.desktop` entry, `systemd --user` service, `70-scrdeck-usb.rules`, `.deb` builder (`build-deb.sh`), and `install.sh` |
| `icons/` | App icons (`scrdeck.svg`, PNGs, `icon.ico`, `icon.icns`) |
| `tests/host_tests.rs` | Integration tests for default settings, pairing QR output, and headless session lifecycle |

---

## Quick Troubleshooting

- **Black screen or XWayland warning on Linux Wayland**: Run inside a compositor supporting `ext-image-copy-capture-v1` (COSMIC, wlroots/Sway/Hyprland) or X11. XWayland `scrap` captures only black surfaces.
- **CPU fallback instead of GPU VA-API (`openh264(cpu)` in logs)**: Ensure `ffmpeg` and `/dev/dri/renderD128` (`intel-media-va-driver` or `mesa-va-drivers`) are installed and accessible to your user (`video`/`render` group).
- **Slow frame rate when running unoptimized**: Always run performance checks with `cargo run --release`, because debug builds do not vectorize `packed_to_nv12` pixel loops.
- **Verbose pipeline logs**:
  ```bash
  RUST_LOG=info,scrdeck_host=debug cargo run --release --bin scrdeck
  ```
