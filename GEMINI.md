# ScrDeck Engineering Rules

1. **Source of Truth**: Selalu rujuk `@docs/prd_tech_stack_scrdeck.md` sebelum merancang struktur modul atau fitur baru.
2. **Strict Lightweight Policy**: DILARANG menggunakan Electron, Chromium bundle, atau runtime berat di sisi desktop. Target RAM host saat idle < 60 MB.
3. **Core Architecture**:
   - `scrdeck-core`: 100% Rust (networking QUIC via `quinn`, mDNS via `mdns-sd`, binary serialization via `bincode`/`rkyv`, UniFFI bindings untuk mobile).
   - `scrdeck-host`: Tauri v2 + Rust backend + frontend ringan (Svelte/SolidJS) + mode CLI `--headless`.
   - `scrdeck-client`: Flutter untuk UI + Native platform channels (`MediaCodec` di Android, `VideoToolbox`/`Metal` di iPadOS).
4. **Dual-Channel Transport**: Pisahkan jalur unreliable datagram (video frame) dan reliable stream (input keyboard/touchpad & clipboard sync).
5. **Incremental Build**: Kerjakan satu modul per iterasi. Pastikan `cargo check` dan unit test lulus sebelum lanjut ke tahap berikutnya.

## Installed Agent Skills (`~/.agents/skills/`)
Seluruh skill berikut sudah terpasang secara global untuk Antigravity. Baca `SKILL.md` terkait sebelum mengeksekusi tugas:

- **`ponytail`** (`~/.agents/skills/ponytail/SKILL.md`): Standar utama alur kerja rekayasa dan disiplin eksekusi kode di seluruh repositori.
- **`ponytail-audit`** (`~/.agents/skills/ponytail-audit/SKILL.md`): Jalankan di awal sesi untuk mengaudit struktur kode, memetakan kontrak IPC (`invoke`/`listen`), dan mengecek titik rawan sebelum melakukan refactor atau masuk ke tahap baru.
- **`ponytail-debt`** (`~/.agents/skills/ponytail-debt/SKILL.md`): Gunakan untuk melacak dan merapikan *technical debt* (misalnya *hardcoded value* atau kode sementara dari Tahap 1–3) tanpa merusak fungsi yang sudah berjalan.
- **`ponytail-gain`** (`~/.agents/skills/ponytail-gain/SKILL.md`): Gunakan untuk memprioritaskan perubahan berdampak tinggi (*high-leverage improvements*) agar performa tetap ringan dan arsitektur tidak membengkak.
- **`ponytail-review`** (`~/.agents/skills/ponytail-review/SKILL.md`): Wajib dijalankan sebelum menyelesaikan setiap iterasi untuk meninjau kualitas kode, keamanan memori Rust, dan kepatuhan terhadap target RAM/CPU di PRD.
- **`ponytail-help`** (`~/.agents/skills/ponytail-help/SKILL.md`): Rujuk saat membutuhkan panduan penggunaan atau kombinasi alur dari ekosistem skill `ponytail`.
- **`frontend-design`** (`~/.agents/skills/frontend-design/SKILL.md`): Gunakan khusus untuk merombak UI `scrdeck-host` dan merancang antarmuka `scrdeck-client`.

## UI Refactoring & Frontend Design Rules
- **Active UI Workflow**: Terapkan urutan `ponytail-audit` → refactor UI dengan `frontend-design` → verifikasi akhir dengan `ponytail-review`.
- **Preserve Backend Contracts**: JANGAN menghapus, mengubah nama, atau memutus fungsi Tauri `invoke()`, Tauri `listen()` event, maupun tipe data state yang sudah terhubung ke `scrdeck-core`.
- **Aesthetic Direction**: *Precision hardware utility* (gaya Teenage Engineering / Raycast)—tipografi monospace untuk angka telemetri (FPS, ms, bitrate, IP/PIN), kontras tinggi, tata letak padat tapi rapi, dan dukungan dark/light mode otomatis.
- **Zero-Bloat UI**: Tetap pertahankan konsumsi RAM host < 60 MB. Dilarang menambah library UI berat; gunakan CSS murni / Tailwind dan ikon SVG inline.