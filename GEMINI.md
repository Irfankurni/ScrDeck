# ScrDeck Engineering Rules

1. **Source of Truth**: Selalu rujuk `@docs/prd_tech_stack_scrdeck.md` sebelum merancang struktur modul atau fitur baru.
2. **Strict Lightweight Policy**: DILARANG menggunakan Electron, Chromium bundle, atau runtime berat di sisi desktop. Target RAM host saat idle < 60 MB.
3. **Core Architecture**:
   - `scrdeck-core`: 100% Rust (networking QUIC via `quinn`, mDNS via `mdns-sd`, binary serialization via `bincode`/`rkyv`, UniFFI bindings untuk mobile).
   - `scrdeck-host`: Tauri v2 + Rust backend + frontend ringan (Svelte/SolidJS) + mode CLI `--headless`.
   - `scrdeck-client`: Flutter untuk UI + Native platform channels (`MediaCodec` di Android, `VideoToolbox`/`Metal` di iPadOS).
4. **Dual-Channel Transport**: Pisahkan jalur unreliable datagram (video frame) dan reliable stream (input keyboard/touchpad & clipboard sync).
5. **Incremental Build**: Kerjakan satu modul per iterasi. Pastikan `cargo check` dan unit test lulus sebelum lanjut ke tahap berikutnya.

## UI Refactoring & Frontend Design Rules
- **Active Skill**: Gunakan skill `frontend-design` untuk merombak UI `scrdeck-host` dan merancang `scrdeck-client`.
- **Preserve Backend Contracts**: JANGAN menghapus, mengubah nama, atau memutus fungsi Tauri `invoke()`, Tauri `listen()` event, maupun tipe data state yang sudah terhubung ke `scrdeck-core`.
- **Aesthetic Direction**: *Precision hardware utility* (gaya Teenage Engineering / Raycast)—tipografi monospace untuk angka telemetri (FPS, ms, bitrate, IP/PIN), kontras tinggi, tata letak padat tapi rapi, dan dukungan dark/light mode otomatis.
- **Zero-Bloat UI**: Tetap pertahankan konsumsi RAM host < 60 MB. Dilarang menambah library UI berat; gunakan CSS murni / Tailwind dan ikon SVG inline.