# Product Requirements Document (PRD)

**Nama Proyek:** **ScrDeck** *(Subjudul Aplikasi: ScrDeck — Second Display & Touchpad)*

**Versi Dokumen:** 1.2 (Finalisasi Nama Proyek: ScrDeck)

**Platform Target:**

* **Host (PC/Laptop):** Windows (10/11), macOS (12+), Linux (Ubuntu/Fedora/Arch - X11 & Wayland)

* **Client (Tablet):** Android (10+) & iPadOS (15+)

## 1. Ringkasan Produk (Product Overview)

### 1.1 Visi Produk

**ScrDeck** adalah aplikasi utilitas *cross-platform* yang ringan dan berlatensi rendah untuk mengubah tablet Android maupun iPad menjadi layar kedua (*external display*), *precision touchpad*, serta *keyboard* nirkabel/kabel bagi laptop atau PC berbasis Windows, macOS, maupun Linux—lengkap dengan sinkronisasi *clipboard* dua arah yang mulus.

### 1.2 Latar Belakang & Masalah

Sebagian besar solusi *external display* saat ini bersifat eksklusif pada ekosistem tertentu (misalnya *Sidecar* hanya untuk Mac + iPad, atau *SuperDisplay* yang fokus pada Windows + Android) atau terasa berat karena memakan banyak RAM dan baterai. Selain itu, pengguna lintas ekosistem (misalnya laptop Windows/Linux dengan iPad) sering kesulitan memindahkan teks/tautan antar perangkat serta membutuhkan kontrol kursor dan ketikan jarak jauh saat laptop terhubung ke monitor besar atau proyektor.

### 1.3 Target Pengguna (User Persona)

1. **Developer & Remote Worker:** Membutuhkan layar kedua portabel saat bekerja di kafe/perjalanan untuk menaruh terminal, dokumentasi, atau aplikasi chat, serta menyalin *snippet* kode antar perangkat secara instan.

2. **Desainer & Ilustrator:** Memanfaatkan layar sentuh dan *stylus* (Apple Pencil / S-Pen) tablet sebagai *drawing pad* di PC/Mac.

3. **Presenter, Dosen & Mahasiswa:** Menggunakan tablet sebagai monitor tambahan untuk mencatat, atau mengubah tablet menjadi *remote keyboard & touchpad* saat melakukan presentasi atau mengontrol PC dari sofa/meja jauh.

## 2. Tujuan & Metrik Keberhasilan (KPIs)

| Metrik | Target Performa |
| :--- | :--- |
| **Latensi Video (USB Wired)** | $< 20\text{ ms}$ (*glass-to-glass latency*) |
| **Latensi Video (Wi-Fi 5GHz/6GHz)** | $< 40\text{ ms}$ |
| **Latensi Input (Keyboard & Touchpad)** | $< 10\text{ ms}$ |
| **Sinkronisasi Clipboard (Teks)** | $< 100\text{ ms}$ (*real-time background sync*) |
| **Frame Rate** | Stabil di $60\text{ FPS}$ (opsi $90/120\text{ FPS}$ untuk layar *high refresh rate*) |
| **Konsumsi RAM (Desktop Host)** | $< 60\text{ MB}$ saat *idle*, $< 120\text{ MB}$ saat *streaming* 1080p |
| **Konsumsi CPU (Desktop Host)** | $< 8\%$ (menggunakan *Hardware Video Encoding* GPU) |

## 3. Ruang Lingkup Fitur (Feature Requirements)

### 3.1 Fase 1: Minimum Viable Product (MVP - P0)

1. **Mode Tampilan Ganda (Display Mode):**

   * **Extend Display:** Menambah ruang kerja baru yang independen (membuat *virtual monitor* di OS Host).

   * **Mirror Display:** Menduplikasi layar utama laptop ke tablet.

2. **Mode Virtual Keyboard & Precision Touchpad (Companion Mode):**

   * **Precision Touchpad:** Mengubah layar tablet menjadi *trackpad* laptop dengan akurasi tinggi, akselerasi kursor alami, klik kiri/kanan, *two-finger scroll*, *pinch-to-zoom*, serta gestur *multi-finger swipe* (pindah *virtual desktop* / *App Exposé*).

   * **Full-Featured Virtual Keyboard:** Menyediakan tata letak *keyboard* lengkap di layar tablet, termasuk baris tombol fungsi (`F1–F12`), tombol *modifier* (`Ctrl`, `Alt`, `Shift`, `Cmd/Win`), tombol navigasi (panah, `Home`, `End`, `PgUp/PgDn`), dan tombol *shortcut* cepat.

   * **Input-Only Mode (Hemat Baterai):** Opsi untuk menjalankan mode *Keyboard & Touchpad* saja tanpa mengaktifkan *streaming* layar video (menghemat baterai tablet dan *bandwidth* Wi-Fi hingga $> 85\%$).

   * **Quick Overlay Input:** Saat sedang dalam mode *Extend/Mirror Display*, pengguna dapat memunculkan *floating keyboard* atau mengaktifkan gestur *trackpad* langsung di atas layar tanpa memutus tampilan.

3. **Berbagi Clipboard Dua Arah (Universal Clipboard Sync):**

   * **Sinkronisasi Teks Otomatis:** Teks biasa (*plain text*) maupun tautan (URL) yang disalin (`Ctrl+C` / `Cmd+C`) di laptop otomatis tersedia di *clipboard* tablet untuk langsung di-`Paste`, dan sebaliknya.

   * **Toggle Privasi Cepat:** Tombol *pause/mute* sinkronisasi *clipboard* sementara (misalnya saat pengguna sedang menyalin kata sandi atau data sensitif).

4. **Koneksi Dual-Mode (Hybrid):**

   * **Wi-Fi (LAN):** Deteksi perangkat otomatis di jaringan yang sama (mDNS/Zeroconf) serta opsi koneksi manual via IP atau scan **QR Code**.

   * **Kabel USB (Zero-Lag & Sambil Mengisi Daya):**

     * **Android:** Menggunakan protokol ADB *port forwarding* / USB accessory.

     * **iPadOS:** Menggunakan protokol `usbmuxd` melalui kabel USB-C / Lightning.

5. **Manajemen Resolusi, Orientasi & Sentuh Dasar:**

   * Penyesuaian otomatis dengan resolusi asli tablet atau pilihan preset (1080p, 2K, HiDPI/Retina scaling) serta rotasi otomatis (*Portrait* / *Landscape*).

   * Kontrol sentuh langsung (*direct touch*) pada mode layar kedua.

6. **Hardware-Accelerated Streaming:**

   * Encoding video H.264 / H.265 langsung melalui GPU laptop agar tidak membebani CPU.

### 3.2 Fase 2: Pengembangan Lanjutan (Post-MVP - P1)

1. **Rich Clipboard (Gambar & File Kecil):** Mendukung sinkronisasi gambar hasil *screenshot* dan transfer file kecil (misalnya dokumen PDF atau foto $< 25\text{ MB}$) melalui mekanisme *copy-paste*.

2. **Riwayat Clipboard (Clipboard History):** Menyimpan $10$ riwayat teks terakhir yang disinkronkan di dalam panel aplikasi agar mudah dipanggil kembali.

3. **Dukungan Stylus Penuh:** Meneruskan data *pressure sensitivity* (tekanan), *tilt* (kemiringan), dan *palm rejection* dari Apple Pencil & S-Pen ke OS Host.

4. **Custom Macro & Shortcut Bar:** Pengguna dapat membuat tombol *shortcut* kustom di bagian atas *virtual keyboard* (misalnya tombol khusus untuk *shortcut* Photoshop, VS Code, atau OBS).

5. **Adaptive Bitrate & Audio Routing:** Penyesuaian *bitrate* otomatis saat sinyal Wi-Fi melemah serta penerusan audio laptop ke speaker tablet.

## 4. Alur Pengguna (User Flow)

1. **Instalasi Awal:** Pengguna menginstal **ScrDeck Host** di laptop (termasuk driver *Virtual Display* saat proses instalasi pertama kali) dan aplikasi **ScrDeck** di tablet.

2. **Pairing:**

   * *Via USB:* Colokkan kabel USB $\rightarrow$ aplikasi otomatis mendeteksi perangkat $\rightarrow$ pilih mode (**Extend Display** atau **Touchpad & Keyboard Only**).

   * *Via Wi-Fi:* Pastikan laptop dan tablet berada di Wi-Fi yang sama $\rightarrow$ pilih nama laptop yang muncul di layar tablet (atau scan QR Code di desktop).

3. **Penggunaan Aktif:**

   * *Skenario Layar Kedua:* Layar virtual muncul di pengaturan display OS. Pengguna dapat menggeser posisi layar dan memindahkan jendela aplikasi ke tablet.

   * *Skenario Remote Input:* Pengguna beralih ke tab **Touchpad / Keyboard** di tablet untuk menggerakkan kursor di layar utama PC dan mengetik teks dengan latensi instan.

   * *Skenario Clipboard:* Pengguna menekan `Ctrl+C` pada tautan di browser laptop, lalu langsung menempelkannya (`Paste`) di aplikasi catatan tablet tanpa perlu menekan tombol kirim manual.

## 5. Persyaratan Non-Fungsional & Keamanan

* **Background Daemon & CLI:** Aplikasi desktop (`scrdeck`) berjalan ringan di *System Tray / Menu Bar*, memiliki opsi *Auto-start on boot*, serta mendukung argumen CLI ringan untuk *power user* (misalnya `scrdeck --headless` di Linux).

* **Keamanan Jaringan & Clipboard:** Seluruh lalu lintas data (video, input *keyboard*, dan isi *clipboard*) dienkripsi secara *end-to-end* menggunakan TLS/DTLS serta verifikasi PIN/QR saat *pairing* pertama kali.

* **Privasi Lokal:** Tidak ada data layar, ketikan, maupun riwayat *clipboard* yang dikirim ke server cloud; seluruh transmisi bersifat *peer-to-peer* lokal (LAN / USB).

## 6. Risiko Teknis & Mitigasi

| Tantangan Teknis | Mitigasi |
| :--- | :--- |
| **Pembuatan Virtual Display di Tiap OS** | Menggunakan driver khusus per OS: **IddCx** (Windows), **CGVirtualDisplay** (macOS), dan **EVDI / Xorg Dummy / Wayland Virtual Output** (Linux). |
| **Batasan Background Clipboard di iPadOS & Android 10+** | OS mobile membatasi pembacaan *clipboard* saat aplikasi berada di *background*. Mitigasi: Melakukan sinkronisasi otomatis saat aplikasi aktif di *foreground* (seperti saat mode display/touchpad berjalan) dan menyediakan tombol cepat **"Send Clipboard"** pada notifikasi/widget saat berpindah aplikasi. |
| **Pemetaan Keycode Lintas OS (Windows vs macOS vs Linux)** | Membuat tabel translasi *scancode* universal di dalam *Rust Core* agar tombol seperti `Cmd` di iPad terpetakan akurat ke `Win/Super` atau `Ctrl` sesuai OS Host. |
| **Koneksi USB iPad di Windows & Linux** | Membundel library open-source `libimobiledevice` (`usbmuxd`) untuk komunikasi *socket* via kabel Lightning/USB-C. |

# Rekomendasi Tech Stack (Ringan & Cross-Platform)

Untuk aplikasi yang berjalan terus-menerus di latar belakang seperti *screen extender* dan *input controller*, **hindari Electron** karena membundel browser Chromium penuh (memakan $150\text{--}300\text{ MB}$ RAM saat *idle*).

Gunakan arsitektur **"Shared Rust Core + Native Hardware Bridges + Lightweight UI"**:

## 1. Core Engine & Networking (Shared di Semua OS)

* **Bahasa Utama:** **Rust** (`scrdeck-core`)

  * **Alasan:** Tidak memiliki *Garbage Collector* (menghilangkan risiko *micro-stutter* saat mengirim $60\text{--}120$ frame per detik maupun *event* kursor *touchpad*), ukuran binary sangat kecil ($\sim 5\text{--}15\text{ MB}$), pemakaian RAM super irit, dan aman untuk pemrosesan multithreading.

  * **Shared Library ke Mobile:** Menggunakan **Mozilla UniFFI**, kode protokol jaringan, enkripsi, translasi *keycode*, dan sinkronisasi *clipboard* di Rust dikompilasi langsung menjadi library native untuk Android (`.so` via JNI) dan iPadOS (`.xcframework`).

* **Arsitektur Dual-Channel Transport (QUIC via `quinn` crate):**

  * **Unreliable Datagram Channel:** Digunakan khusus untuk *streaming* frame video (jika 1 paket terlambat, langsung dilewati agar layar tidak *lag*).

  * **Reliable Ordered Stream Channel:** Digunakan khusus untuk **event Keyboard, klik Touchpad, dan data Clipboard** sehingga tidak ada satu pun huruf yang hilang atau tertukar urutannya saat pengguna mengetik cepat.

* **Device Discovery:** `mdns-sd` (mDNS/Zeroconf) untuk pencarian perangkat otomatis di Wi-Fi.

## 2. Desktop Host (`scrdeck-host` — Windows, macOS, Linux)

* **UI Framework:** **Tauri v2** (Backend Rust + Frontend ringan dengan Svelte / SolidJS / Vanilla TS) atau **Slint** (100% Native Rust UI).

  * *Alasan:* Tauri menggunakan *WebView bawaan OS* (`WebView2` di Windows, `WKWebView` di macOS, `WebKitGTK` di Linux) sehingga RAM hanya terpakai sekitar $30\text{--}50\text{ MB}$.

* **Clipboard Bridge (Cross-Platform):**

  * **`arboard` (Rust Crate):** Library ringan untuk membaca dan menulis teks maupun gambar ke *system clipboard* secara konsisten di Windows, macOS, dan Linux (X11 & Wayland), dikombinasikan dengan *event listener* perubahan *clipboard* OS (`AddClipboardFormatListener` di Windows, `NSPasteboard.changeCount` polling ringan di macOS, dan `wl-clipboard` / X11 event di Linux).

* **Screen Capture API (Low-Overhead):**

  * **Windows:** `Windows.Graphics.Capture` / DXGI Desktop Duplication.

  * **macOS:** `ScreenCaptureKit` (sangat cepat dan hemat daya di Apple Silicon & Intel).

  * **Linux:** `PipeWire` (mendukung Wayland modern & X11 secara seragam).

* **Hardware Video Encoding:** **FFmpeg (`ffmpeg-next`)** atau **GStreamer** yang memanfaatkan GPU:

  * **Windows:** NVENC (NVIDIA), AMF (AMD), QuickSync (Intel).

  * **macOS:** VideoToolbox.

  * **Linux:** VAAPI / NVENC.

* **Input Injection (Touchpad Gestures, Keyboard & Touch):**

  * **Windows:** `SendInput` (untuk gerakan mouse relatif, *scroll wheel*, dan *keyboard scancodes*) serta Virtual HID Driver (untuk dukungan tekanan *stylus* dan gestur *precision touchpad* native).

  * **macOS:** `CoreGraphics` (`CGEventCreateMouseEvent`, `CGEventCreateKeyboardEvent`, `CGEventCreateScrollWheelEvent`).

  * **Linux:** `uinput` / `evdev` (membuat perangkat *virtual mouse, trackpad, touchscreen,* dan *keyboard* langsung di level kernel sehingga berfungsi di X11 maupun Wayland).

## 3. Tablet Client (`scrdeck-client` — Android & iPadOS)

Untuk sisi tablet, komponen paling berat adalah **Video Decoder** dan **Rendering Surface**, sementara tampilan **Touchpad & Virtual Keyboard** membutuhkan respons sentuhan (*touch sampling rate*) yang instan. Ada dua opsi terbaik:

### Opsi A: Flutter + Native Platform Channels (Efisien untuk Tim Kecil / Solo Dev)

* **UI, Touchpad & Custom Keyboard:** Flutter (1 codebase untuk halaman koneksi, kanvas gestur *multi-touch touchpad*, serta tata letak *custom virtual keyboard* lengkap dengan tombol `F1–F12` dan *modifier*).

* **Native Bridges (Video & Clipboard):**

  * **Android:** `MediaCodec` + `SurfaceView` untuk decoding video GPU, serta `ClipboardManager` (Kotlin) untuk sinkronisasi *clipboard*.

  * **iPadOS:** `VideoToolbox` + `Metal` / `AVSampleBufferDisplayLayer` untuk rendering video latensi nol, pembacaan **Apple Pencil**, serta `UIPasteboard` (Swift) untuk *clipboard*.

### Opsi B: Pure Native UI (Performa & Efisiensi Baterai Maksimal)

* **Android:** Kotlin + Jetpack Compose + NDK (`MediaCodec` + Rust Core).

* **iPadOS:** Swift + SwiftUI + `VideoToolbox` + `Metal` + Rust Core.

## Ringkasan Arsitektur Aliran Data

```text
[PC / Laptop Host - scrdeck-host (Rust Core)]
  1. Virtual Display Driver & OS Screen Capture (DXGI / ScreenCaptureKit / PipeWire)
  2. GPU Hardware Encoder (H.264/H.265 Zero-Copy)
  3. OS Clipboard Watcher & Input Injector (arboard + SendInput/CGEvent/uinput)
  4. Transport Layer: QUIC / USB (ADB / usbmuxd)
          │   ▲                                   ▲
          │   │ (Channel 2: Reliable Stream)      │ (Channel 2: Reliable Stream)
          │   └─► Clipboard Sync (2-Way) ◄────────┤
          ▼ (Channel 1: Low-Latency Video)        │ (Touchpad / Keyboard / Pen Events)
[Tablet Client - scrdeck-client (Android & iPadOS)]
  1. Rust Network Core (UniFFI) ──────────────────┘
  2. Hardware Video Decoder (MediaCodec / VideoToolbox) [Aktif saat Display Mode]
  3. Touchpad Gesture Recognizer, Virtual Keyboard & OS Clipboard Bridge
```