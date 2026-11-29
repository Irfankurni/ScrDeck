# ScrDeck

<div align="center">

**Ultra-low latency Second Display, Precision Touchpad, & Universal Clipboard for Tablets & PCs**

[![Rust](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/tauri-v2-blue.svg?logo=tauri)](https://v2.tauri.app/)
[![Flutter](https://img.shields.io/badge/flutter-3.24%2B-02569B.svg?logo=flutter)](https://flutter.dev/)
[![Protocol](https://img.shields.io/badge/protocol-QUIC%20Dual--Channel-success.svg)](https://quicwg.org/)
[![RAM](https://img.shields.io/badge/host%20idle%20RAM-%3C%2060%20MB-brightgreen.svg)]()
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)]()

*Turn your Android tablet, phone, or iPad into a 60–120 FPS external monitor, precision trackpad, and wireless keyboard companion for Linux, macOS, and Windows.*

</div>

---

## Overview

**ScrDeck** is a lightweight, zero-bloat desktop extension and remote-control utility. Built in Rust, Tauri v2, and Flutter without Electron or bundled Chromium runtimes, the desktop host stays under **60 MB idle RAM** while delivering hardware-accelerated video streaming and sub-10 ms input responsiveness over USB or Wi-Fi.

### Core Capabilities

- **Three Live Pipeline Modes (`Extend`, `Mirror`, `Input-Only`)**:
  - **Extend**: Stream a secondary/virtual display to your tablet as an extra workspace.
  - **Mirror**: Duplicate your primary desktop display in real time.
  - **Input-Only**: Stop video capture and decoding completely to turn your tablet into a low-power precision touchpad + keyboard deck.
- **Zero-Config Direct USB & Wi-Fi Transport**:
  - **Direct USB AOA (Android Open Accessory)**: Plug-and-play wired streaming on Android **without enabling USB Debugging**.
  - **ADB Auto-Reverse**: Automatic `adb reverse` fallback when USB Debugging is enabled.
  - **Wi-Fi LAN + mDNS**: Automatic peer discovery (`_scrdeck._udp.local`) plus instant QR Code & 6-digit PIN pairing (auto-rotating every 3 minutes).
- **Dual-Channel QUIC (`quinn`)**: Unreliable datagrams for zero-backpressure video frames paired with reliable ordered streams for keyboard, mouse, and clipboard events.
- **Hardware-Accelerated Video Pipeline**:
  - **Host**: GPU encoding via `h264_vaapi`, `h264_nvenc`, `h264_qsv`, `h264_amf`, or `h264_videotoolbox` with automatic `OpenH264` fallback.
  - **Mobile**: Zero-copy decoding via Android `MediaCodec` and Apple `VideoToolbox / Metal`.
- **Two-Pane Desktop Host App**: Resizable frameless desktop workspace with in-app window controls (minimize, maximize, hide-to-tray), automatic/manual Light & Dark themes, live telemetry (`FPS`, `RTT ms`, `Mb/s`), and mDNS peer scanning.
- **Universal Clipboard Sync**: Bidirectional text sync with SHA-256 anti-echo protection and a 1-tap Privacy Mute toggle.

---

## System Architecture

```mermaid
flowchart TD
    subgraph Host["Desktop Host (scrdeck-host)"]
        H_CAP["Screen Capture<br/>(PipeWire / ScreenCaptureKit / DXGI)"]
        H_ENC["Hardware Video Encoder<br/>(VAAPI / NVENC / QSV / VideoToolbox / OpenH264)"]
        H_CORE["scrdeck-core (Rust)<br/>QUIC Server & TLS"]
        H_INJ["Input Injector & Clipboard<br/>(enigo & arboard)"]
        H_UI["Tauri v2 Desktop App / Headless CLI"]

        H_CAP --> H_ENC --> H_CORE
        H_CORE --> H_INJ
        H_UI <--> H_CORE
    end

    subgraph Transport["Dual-Channel Transport Layer"]
        CH1["Unreliable Datagrams<br/>(Video Frame Chunks)"]
        CH2["Reliable Ordered Stream<br/>(Keyboard / Mouse / Clipboard)"]
    end

    subgraph Client["Mobile / Tablet Client (scrdeck-client)"]
        C_FFI["Mozilla UniFFI Bridge<br/>(Kotlin JNI / Swift Staticlib)"]
        C_DEC["Hardware Video Decoder<br/>(MediaCodec / VideoToolbox)"]
        C_UI["Flutter Display HUD, Trackpad & Keyboard"]

        C_FFI --> C_DEC --> C_UI
        C_UI --> C_FFI
    end

    H_CORE -- "Wi-Fi (mDNS / QR) / USB (Direct AOA / ADB)" --> Transport
    Transport --> C_FFI
    CH1 -.-> C_DEC
    CH2 <--> C_FFI
```

---

## Quick Start (End Users)

### 1. Install & Run Desktop Host (`scrdeck-host`)

#### Linux (`.deb` package — Ubuntu / Debian)
```bash
./crates/scrdeck-host/packaging/linux/build-deb.sh
sudo apt install ./target/bundle/scrdeck-host_0.1.0_amd64.deb
```
> Installing the `.deb` automatically sets up the desktop launcher, `systemd --user` service, and `70-scrdeck-usb.rules` so **Direct USB AOA** works without `sudo` or USB Debugging.

#### Linux (User-local install without `.deb`)
```bash
./crates/scrdeck-host/packaging/linux/install.sh
# Optional: enable plug-and-play Direct USB AOA permissions
sudo cp crates/scrdeck-host/packaging/linux/70-scrdeck-usb.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=usb
```

#### Run Desktop App or Headless Server
```bash
# Desktop GUI + System Tray
scrdeck

# Headless CLI Server
scrdeck --headless --port 7878
```

### 2. Install Mobile / Tablet Client (`scrdeck-client`)

- **Android**:
  ```bash
  cd scrdeck-client
  flutter run -d android --release
  ```
- **iPadOS (without a Mac)**:
  1. Trigger the **Build iOS / iPadOS (Unsigned IPA)** GitHub Actions workflow ([build-ios.yml](file:///home/irfan/Documents/project/ScrDeck/.github/workflows/build-ios.yml)).
  2. Download the `ScrDeck-iPadOS-unsigned-ipa` artifact.
  3. Sideload `ScrDeck-iPadOS-unsigned.ipa` onto your iPad with **Sideloadly** or **AltStore / SideStore**, then trust the profile in **Settings → General → VPN & Device Management**.

### 3. Pair & Stream

- **Via Wi-Fi QR Code**: Ensure PC and tablet are on the same LAN, tap the QR scanner icon in `scrdeck-client`, and scan the QR code shown in the host's **Overview** or **Pairing & Peers** view (rotates automatically every 3 minutes).
- **Via Direct USB (Android)**: Plug in a USB cable — **Host PC (USB • Direct AOA)** appears automatically even with USB Debugging turned off.
- **Hideable Mobile HUD**: While streaming, tap **HIDE** on the floating telemetry pill to hide the FPS bar and touch banner for a clean fullscreen display (tap the subtle top-right eye icon to restore).

---

## Repository Structure

```text
ScrDeck/
├── crates/
│   ├── scrdeck-core/       # Rust core: QUIC transport, mDNS discovery, protocol codecs,
│   │                       # input injection (enigo), clipboard (arboard), UniFFI bindings
│   └── scrdeck-host/       # Tauri v2 desktop host, Wayland/DXGI/ScreenCaptureKit capture,
│                           # hardware H.264 encoder, Direct USB AOA + ADB relay, CLI mode
├── scrdeck-client/         # Flutter client for Android & iPadOS
│   ├── android/            # Kotlin bridge, UsbAccessory AOA bridge, MediaCodec decoder
│   ├── ios/                # Swift bridge, VideoToolbox / Metal decoder
│   └── lib/                # Discovery/QR pairing, Display HUD, Trackpad & Keyboard deck
├── .github/workflows/      # CI verification, cross-platform host releases, iPadOS IPA build
└── docs/                   # Architecture notes & technical specifications
```

---

## Development & Verification

### Prerequisites
- **Rust**: `1.80+` (`rustup default stable`)
- **Flutter**: `3.24+` (`flutter --version`)
- **Linux System Dependencies**:
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
                   patchelf libasound2-dev libx11-dev libxtst-dev libxdo-dev \
                   libxcb1-dev libxcb-shm0-dev libxcb-randr0-dev \
                   ffmpeg nasm
  ```

### Build & Test Commands
```bash
# Rust workspace unit & integration tests
cargo test --workspace

# Build release host binary
cargo build --release --package scrdeck-host --bin scrdeck

# Build headless CLI only (no GUI/WebKit dependencies)
cargo check -p scrdeck-host --no-default-features

# Flutter static analysis, tests & Android Kotlin compilation
cd scrdeck-client
flutter analyze
flutter test
cd android && ./gradlew compileDebugKotlin
```

### Regenerating UniFFI Bindings
If you update `crates/scrdeck-core/src/ffi.rs`:
```bash
cargo build --release -p scrdeck-core

# Kotlin (Android)
cargo run -p scrdeck-core --bin uniffi-bindgen -- generate \
  --library target/release/libscrdeck_core.so \
  --language kotlin --out-dir scrdeck-client/android/app/src/main/kotlin --no-format

# Swift (iOS / iPadOS)
cargo run -p scrdeck-core --bin uniffi-bindgen -- generate \
  --library target/release/libscrdeck_core.so \
  --language swift --out-dir scrdeck-client/ios/Runner --no-format
```

> Additional contributor documentation: [crates/scrdeck-host/README.md](file:///home/irfan/Documents/project/ScrDeck/crates/scrdeck-host/README.md) · [docs/scrdeck-host-architecture.md](file:///home/irfan/Documents/project/ScrDeck/docs/scrdeck-host-architecture.md)

---

## Security & Privacy

- **Local-Only Peer-to-Peer**: Video, input, and clipboard traffic never leave your LAN or USB cable.
- **TLS / QUIC Encryption**: All sessions use encrypted QUIC transport (`quinn` + `rustls`).
- **Ephemeral Rotating Pairing**: Host pairing PINs and QR payloads rotate every 3 minutes.
- **1-Tap Clipboard Privacy Mute**: Pause clipboard synchronization anytime from the host UI or system tray.

---

## License

ScrDeck is dual-licensed under the [MIT License](LICENSE) or [Apache 2.0](LICENSE-APACHE).
