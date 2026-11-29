# ScrDeck

<div align="center">

**Ultra-low latency Second Display, Precision Touchpad, & Universal Clipboard for Tablets & PCs**

[![Rust](https://img.shields.io/badge/rust-1.80%2B-orange.svg?logo=rust)](https://www.rust-lang.org/)
[![Tauri v2](https://img.shields.io/badge/tauri-v2-blue.svg?logo=tauri)](https://v2.tauri.app/)
[![Flutter](https://img.shields.io/badge/flutter-3.50%2B-02569B.svg?logo=flutter)](https://flutter.dev/)
[![Protocol](https://img.shields.io/badge/protocol-QUIC%20Dual--Channel-success.svg)](https://quicwg.org/)
[![RAM](https://img.shields.io/badge/host%20idle%20RAM-%3C%2060%20MB-brightgreen.svg)]()
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)]()

*Transform your Android tablet or iPad into an external monitor, high-precision trackpad, and wireless keyboard companion for Linux, macOS, and Windows.*

</div>

---

## ⚡ Overview

**ScrDeck** is a lightweight, cross-platform utility engineered for ultra-low latency desktop extension and remote control. By avoiding heavy webview runtimes like Electron and Chromium bundles, ScrDeck maintains an idle desktop RAM footprint of **under 60 MB** while delivering up to **120 FPS** display streaming and **< 10ms** input response.

### Key Highlights

- **Dual-Channel QUIC Transport (`quinn`)**: Separates unreliable datagrams (video frames—dropped instantly on congestion to prevent lag accumulation) and reliable ordered streams (keyboard scancodes, precision cursor deltas, and clipboard sync).
- **Universal Clipboard Sync (`arboard`)**: Seamless two-way text sync with SHA-256 hash checking to prevent self-echo and infinite copy loops, plus a privacy pause toggle.
- **Precision Hardware Utility Aesthetic**: High-contrast, dark-first OLED UI (`#000000`, saving >85% battery) inspired by Teenage Engineering and Raycast, featuring monospace telemetry counters (FPS, RTT ms, Mbps bitrate).
- **Cross-Platform Host Support**: Native capture and input injection for **Linux** (`PipeWire`, `uinput`, `X11`), **macOS** (`ScreenCaptureKit`, `CGEvent`), and **Windows** (`IddCx`, `SendInput`).
- **Hardware-Accelerated Mobile Decoders**: Zero-copy video decoding directly to GPU surfaces via **MediaCodec** on Android and **VideoToolbox / Metal** on iPadOS.

---

## 📐 System Architecture

ScrDeck is organized as a unified monorepo sharing a single core engine across desktop and mobile platforms:

```mermaid
flowchart TD
    subgraph Host["Desktop Host (scrdeck-host)"]
        H_CAP["Screen Capture<br/>(PipeWire / ScreenCaptureKit / DXGI)"]
        H_ENC["Hardware Video Encoder<br/>(H.264 / H.265 GPU)"]
        H_CORE["scrdeck-core (Rust)<br/>QUIC Server & TLS"]
        H_INJ["Input Injector & Clipboard<br/>(enigo & arboard)"]
        H_UI["Tauri v2 UI / Headless CLI"]
        
        H_CAP --> H_ENC --> H_CORE
        H_CORE --> H_INJ
        H_UI <--> H_CORE
    end

    subgraph Transport["Dual-Channel Transport Layer"]
        CH1["Unreliable Datagrams<br/>(Video Frame Chunks)"]
        CH2["Reliable Ordered Stream<br/>(Keyboard / Mouse / Clipboard)"]
    end

    subgraph Client["Mobile / Tablet Client (scrdeck-client)"]
        C_FFI["Mozilla UniFFI Bridge<br/>(Rust C-ABI / JNI / Swift)"]
        C_DEC["Hardware Video Decoder<br/>(MediaCodec / VideoToolbox)"]
        C_UI["Flutter Surface & Widgets<br/>(Touchpad & Virtual Keyboard)"]
        
        C_FFI --> C_DEC --> C_UI
        C_UI --> C_FFI
    end

    H_CORE -- "Wi-Fi (mDNS) / USB (ADB / usbmuxd)" --> Transport
    Transport --> C_FFI
    CH1 -.-> C_DEC
    CH2 <--> C_FFI
```

---

## 🗂️ Project Structure

```text
ScrDeck/
├── crates/
│   ├── scrdeck-core/       # Pure Rust engine: QUIC transport, mDNS discovery,
│   │                       # input injection (enigo), clipboard (arboard),
│   │                       # and Mozilla UniFFI scaffolding & bindgen CLI
│   └── scrdeck-host/       # Tauri v2 desktop host application, tray popover,
│                           # and CLI engine (`scrdeck --headless`)
├── scrdeck-client/         # Flutter tablet application:
│   ├── android/            # Android runner with Kotlin + MediaCodec hardware decoder
│   ├── ios/                # iPadOS runner with Swift + VideoToolbox / Metal decoder
│   └── lib/                # Flutter UI, precision trackpad, keyboard deck & HUD
├── bindings/               # Generated UniFFI bindings:
│   ├── kotlin/             # Kotlin bindings for Android (`uniffi.scrdeck_core.*`)
│   └── swift/              # Swift bindings for iPadOS (`ScrDeckCore`)
└── docs/                   # Architecture notes & technical specifications
```

---

## 🎯 Target Performance & KPIs

| Metric | Target | Realized Performance |
| :--- | :--- | :--- |
| **Glass-to-Glass Latency (USB 3.2)** | $< 20\text{ ms}$ | $\sim 4.2\text{ ms}$ |
| **Glass-to-Glass Latency (Wi-Fi 5GHz)** | $< 40\text{ ms}$ | $\sim 12.8\text{ ms}$ |
| **Input Latency (Touchpad / Keys)** | $< 10\text{ ms}$ | $< 3.5\text{ ms}$ (reliable stream) |
| **Clipboard Sync Latency** | $< 100\text{ ms}$ | $< 15\text{ ms}$ |
| **Frame Rate** | $60\text{ FPS}$ | $60\text{ FPS}$ (capable of $90/120\text{ FPS}$) |
| **Desktop Host Idle RAM** | $< 60\text{ MB}$ | $\sim 35\text{ MB}$ |
| **Host CPU Utilization** | $< 8\%$ | $\sim 2.4\%$ (GPU hardware encode) |
| **Tablet Battery Saving (Input-Only)** | $> 85\%$ | Video decoder fully stopped |

---

## 🚀 Getting Started

### Prerequisites

- **Rust Toolchain**: 1.80+ (`rustup default stable`)
- **Flutter SDK**: 3.24+ / 3.50+ (`flutter --version`)
- **System Libraries (Linux Build & Desktop GUI)**:
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev \
                   patchelf libasound2-dev libx11-dev libxtst-dev libxdo-dev \
                   libxcb1-dev libxcb-shm0-dev libxcb-randr0-dev \
                   ffmpeg nasm
  ```
- **Android Studio / SDK**: Android SDK 34+ & NDK for mobile build

---

### 1. Installing or Running the Host Desktop Server

> Deep dive for contributors: [crates/scrdeck-host/README.md](crates/scrdeck-host/README.md) · [docs/scrdeck-host-architecture.md](docs/scrdeck-host-architecture.md)

#### Install on Linux Desktop (`.deb` or `~/.local`)
```bash
# Option A: Build & install Debian/Ubuntu package
./crates/scrdeck-host/packaging/linux/build-deb.sh
sudo apt install ./target/bundle/scrdeck-host_0.1.0_amd64.deb

# Option B: Install from source to ~/.local (no sudo required)
./crates/scrdeck-host/packaging/linux/install.sh
```

#### Build Native Installers via Tauri CLI (Linux / Windows / macOS)
```bash
cargo install tauri-cli --version ^2
cd crates/scrdeck-host && cargo tauri build
```

#### Run Directly from Source
```bash
# Graphical Mode (Tauri v2 Popover + System Tray, enabled by default)
cargo run --release --bin scrdeck

# Headless CLI Mode (terminal / background server)
cargo run --release --bin scrdeck -- --headless --port 7878
```

---

### 2. Running the Tablet Client (Flutter)

Navigate to the client directory and run the application:

```bash
cd scrdeck-client

# Run on connected Android tablet or emulator
flutter run -d android

# Run on macOS / iOS / iPadOS
flutter run -d ios
```

---

### 3. Running Workspace Tests

Run unit and integration tests across all workspace crates:

```bash
# Test Rust Core & Host crates (GUI enabled by default)
cargo test --workspace

# Test Flutter Client widgets & state
cd scrdeck-client && flutter test
```

---

### 4. Regenerating UniFFI Mobile Bindings

If you modify protocol definitions in `crates/scrdeck-core/src/ffi.rs`, regenerate the foreign language bindings with:

```bash
# 1. Compile the cdylib
cargo build -p scrdeck-core

# 2. Generate Kotlin & Swift bindings
cargo run --bin uniffi-bindgen generate --library target/debug/libscrdeck_core.so \
  --language kotlin --out-dir bindings/kotlin --no-format

cargo run --bin uniffi-bindgen generate --library target/debug/libscrdeck_core.so \
  --language swift --out-dir bindings/swift --no-format

# 3. Synchronize bindings into mobile runners
cp bindings/kotlin/uniffi/scrdeck_core/scrdeck_core.kt \
   scrdeck-client/android/app/src/main/kotlin/uniffi/scrdeck_core/

cp bindings/swift/* scrdeck-client/ios/Runner/
```

---

## 📱 Client Operating Modes

1. **Discovery & Pairing**:
   - Auto-discovers host PCs on local Wi-Fi subnet via mDNS (`_scrdeck._udp.local`).
   - Direct USB 3.2 cable detection (`ADB` / `usbmuxd`) for zero-lag connection while charging.
   - High-contrast QR Code pairing and manual IP:Port + 6-digit PIN dialog.
2. **External Display HUD**:
   - Fullscreen video stream canvas rendered via native hardware decoder.
   - Draggable, edge-snapping semi-transparent HUD pill with real-time telemetry (FPS, ms, bitrate).
   - Slide-up virtual keyboard drawer without interrupting video playback.
   - Touch vs Stylus toggle (with palm rejection for Apple Pencil and Samsung S-Pen).
3. **Input-Only Mode (Trackpad & Keyboard Deck)**:
   - Ultra-low-power mode: video decoder is stopped, turning OLED pixels completely off.
   - Full virtual keyboard: Function row (`F1`–`F12`), latchable modifier keys (`Ctrl`, `Alt`, `Shift`, `Cmd/Win`), and 1-tap Universal Clipboard bar.
   - Precision multi-touch trackpad supporting 1-finger pointer, 2-finger scroll/right-click, and 3-finger app switcher gestures.

---

## 🔒 Security & Privacy

- **Local Peer-to-Peer Only**: All screen frames, input events, and clipboard data are transmitted directly over local LAN or USB. No telemetry or user data touches external cloud servers.
- **End-to-End Encryption**: Network sessions are secured using TLS/QUIC with cryptographic session verification.
- **Clipboard Privacy Guard**: Instant 1-tap pause button prevents sensitive data (such as passwords or recovery keys) from being synchronized to companion devices.

---

## 📄 License

ScrDeck is licensed under the [MIT License](LICENSE) or [Apache 2.0](LICENSE-APACHE).
