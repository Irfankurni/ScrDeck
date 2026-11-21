# ScrDeck Client (Flutter Mobile & Tablet)

Aplikasi klien tablet Android & iPadOS untuk **ScrDeck** (Second Display, Precision Touchpad, & Universal Clipboard Companion) yang dirancang menggunakan bahasa desain *precision hardware utility* (gaya Teenage Engineering / Raycast), hemat daya *dark-first OLED friendly*, serta dioptimalkan secara ergonomis untuk interaksi jari (*direct touch*) dan *stylus* (Apple Pencil & Samsung S-Pen).

---

## 1. Arsitektur & Prinsip Desain

* **Aesthetic Direction:** *Precision Hardware Utility* — tipografi monospace (`SF Mono` / `JetBrains Mono` / `ui-monospace`), kontras tinggi, aksen keselamatan taktis (*Safety Amber* `#F59E0B`, *Active Link Emerald* `#10B981`, *High-Voltage Cyan* `#06B6D4`), dan *hairline technical borders* (`rgba(255,255,255,0.08)`).
* **OLED-First Battery Efficiency:** Latar belakang *True Black* (`#000000`) pada mode Input-Only untuk mematikan piksel layar OLED/AMOLED, menghemat konsumsi baterai tablet hingga $> 85\%$.
* **Ergonomi Jari & Stylus:** Ukuran target sentuh minimal $44\text{dp} \times 44\text{dp}$, pemisahan mode *Touch* vs *Stylus* (dengan *palm rejection* dan pendeteksi tekanan *pressure sensitivity*), serta *sampling rate* sentuh hingga 240Hz.

---

## 2. Tiga Layar Utama (Primary Screens)

### Layar 1: Discovery & Pairing Screen (`lib/screens/discovery_pairing_screen.dart`)
1. **Banner Deteksi USB 3.2 Kabel Langsung:** Menampilkan status koneksi kabel (ADB / usbmuxd) dengan indikator latensi nol (*0-Lag Wired < 15ms*).
2. **Daftar Host mDNS LAN Otomatis:** Kartu host PC Windows, macOS, dan Linux yang otomatis terdeteksi via mDNS di subnet Wi-Fi lokal, lengkap dengan badge OS dan estimasi ping RTT.
3. **Pemindai QR Code & Dialog Manual IP/PIN:** Akses cepat pemindai kamera untuk memindai QR Code dari `scrdeck-host` serta form input manual IP:Port + PIN verifikasi 6-digit.
4. **Mode Selector:** Pilihan cepat sebelum terhubung: `[EXTEND DISPLAY]`, `[MIRROR DISPLAY]`, dan `[INPUT-ONLY TRACKPAD]`.

### Layar 2: External Display HUD (Floating Pill) (`lib/screens/display_hud_screen.dart`)
1. **Layar Penuh Stream Video:** Menampilkan stream H.264/H.265 latensi rendah yang di-decode secara hardware (`MediaCodec` di Android, `VideoToolbox`/`Metal` di iPadOS).
2. **Floating Pill HUD Semi-Transparan:**
   - Menampilkan telemetri real-time: **FPS aktual** (misal `60.0 FPS`), **Latensi RTT** (`12.4ms`), dan **Bitrate** (`15.0M`).
   - Dapat digeser bebas (*draggable*) dan otomatis menempel ke tepi layar (*edge-snapping*).
3. **Akses Cepat Taktil:**
   - **`[KB]` Toggle Virtual Keyboard:** Memunculkan keyboard overlay dari bawah tanpa memutus tampilan stream.
   - **`[TOUCH / PEN]` Mode Switcher:** Beralih antara sentuhan jari langsung dan mode stylus Apple Pencil / S-Pen (dengan *palm rejection*).
   - **`[ROT]` Orientasi:** Rotasi tampilan 0°, 90°, 180°, 270°.
   - **`[EXIT]` Disconnect:** Memutuskan sesi stream secara aman.

### Layar 3: Input-Only Mode (Trackpad & Keyboard Deck) (`lib/screens/input_only_deck_screen.dart`)
Layar hemat daya tanpa video stream untuk mengontrol laptop/PC dari jarak jauh:
1. **Bar Atas — Full Virtual Keyboard Deck:**
   - Baris tombol fungsi lengkap: `Esc`, `Tab`, `F1`–`F12`.
   - Tombol *Modifier* dengan status pengunci (*latching state*) dan lampu LED indikator: `Ctrl`, `Alt`, `Shift`, `Cmd/Win`.
   - Tombol navigasi: Panah arah, `Bksp`, `Enter`, `Space`.
   - **Universal Clipboard Bar:** Tombol 1-tap **`SEND`** (kirim teks lokal ke PC), **`PASTE`** (ambil teks dari PC), status privasi mute, dan preview teks tersinkronkan.
2. **Area Bawah — Precision Multi-Touch Trackpad:**
   - Gestur 1-Jari: Pergerakan kursor mouse halus dengan akselerasi relatif.
   - Gestur 2-Jari: *Smooth scrolling* vertikal/horizontal dan *two-finger tap* untuk klik kanan.
   - Gestur 3-Jari: *Swipe up* untuk Mission Control / Task View / Exposé dan *swipe left/right* untuk berpindah virtual desktop.
   - Tombol fisik virtual *Left Click* dan *Right Click* di tepi bawah dengan getaran haptik (*HapticFeedback*).

---

## 3. Struktur Berkas Proyek

```text
scrdeck-client/
├── pubspec.yaml
├── README.md
└── lib/
    ├── main.dart
    ├── theme/
    │   └── scrdeck_theme.dart          # Token warna OLED, tipografi monospace, dan tema gelap
    ├── models/
    │   ├── host_device.dart            # Model perangkat host mDNS / USB
    │   └── telemetry_metrics.dart      # Model metrik telemetri streaming
    ├── widgets/
    │   ├── floating_hud_pill.dart      # Widget floating pill HUD semi-transparan
    │   ├── virtual_keyboard_deck.dart  # Virtual keyboard (Esc, Tab, F1-F12, modifiers)
    │   └── precision_trackpad.dart     # Kanvas touchpad multi-touch & tombol klik virtual
    └── screens/
        ├── discovery_pairing_screen.dart # Layar 1: mDNS, USB, scan QR, selector mode
        ├── display_hud_screen.dart       # Layar 2: External display HUD & surface
        └── input_only_deck_screen.dart   # Layar 3: Input-only trackpad & keyboard deck
```
