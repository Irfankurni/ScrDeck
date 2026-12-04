import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import '../models/host_device.dart';
import '../theme/scrdeck_theme.dart';

/// Result object returned by the QR Scanner modal
class QrPairingResult {
  final HostDevice host;
  final String pin;
  final String? fingerprint;

  const QrPairingResult({
    required this.host,
    required this.pin,
    this.fingerprint,
  });
}

/// Precision hardware utility styled QR Code Scanner Modal
class QrScannerModal extends StatefulWidget {
  const QrScannerModal({super.key});

  @override
  State<QrScannerModal> createState() => _QrScannerModalState();
}

class _QrScannerModalState extends State<QrScannerModal> {
  late final MobileScannerController _controller;
  bool _hasScanned = false;

  @override
  void initState() {
    super.initState();
    _controller = MobileScannerController(
      detectionSpeed: DetectionSpeed.noDuplicates,
      facing: CameraFacing.back,
      formats: const [BarcodeFormat.qrCode],
      torchEnabled: false,
    );
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _handleBarcode(BarcodeCapture capture) {
    if (_hasScanned) return;
    final barcodes = capture.barcodes;
    if (barcodes.isEmpty) return;

    for (final barcode in barcodes) {
      final raw = barcode.rawValue;
      if (raw != null && raw.isNotEmpty) {
        // Parse scrdeck:// URI or fallback IP:PORT before latching _hasScanned
        final result = _parseQrContent(raw);
        if (result != null && mounted) {
          _hasScanned = true;
          HapticFeedback.heavyImpact();
          Navigator.pop(context, result);
          return;
        }
      }
    }
  }

  QrPairingResult? _parseQrContent(String raw) {
    try {
      final uri = Uri.tryParse(raw);
      if (uri != null && uri.scheme == 'scrdeck') {
        final ip = uri.queryParameters['ip'] ?? '127.0.0.1';
        final port =
            int.tryParse(uri.queryParameters['port'] ?? '8443') ?? 8443;
        final pin = uri.queryParameters['pin'] ?? '000000';
        final name = uri.queryParameters['name'] ?? 'Host ($ip)';
        final fingerprint = uri.queryParameters['fp'];

        return QrPairingResult(
          host: HostDevice(
            id: 'qr-$ip',
            name: name,
            ip: ip,
            port: port,
            osType: 'Desktop Host',
            connectionType: HostConnectionType.wifiLan,
            isPaired: true,
          ),
          pin: pin,
          fingerprint: fingerprint,
        );
      }

      // Fallback: direct IP:PORT string (e.g. "192.168.1.10:8443")
      if (raw.contains(':')) {
        final parts = raw.split(':');
        final ip = parts[0].trim();
        final port =
            int.tryParse(parts.length > 1 ? parts[1].trim() : '8443') ?? 8443;
        return QrPairingResult(
          host: HostDevice(
            id: 'qr-$ip',
            name: 'Scanned Host ($ip)',
            ip: ip,
            port: port,
            osType: 'Desktop Host',
            connectionType: HostConnectionType.wifiLan,
            isPaired: false,
          ),
          pin: '000000',
        );
      }
    } catch (_) {}
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final scanWindowSize = MediaQuery.of(context).size.width * 0.65;
    final scanSize = scanWindowSize.clamp(220.0, 320.0);

    return Scaffold(
      backgroundColor: Colors.black,
      body: Stack(
        children: [
          // 1. Live Camera Preview via MobileScanner
          Positioned.fill(
            child: MobileScanner(
              controller: _controller,
              onDetect: _handleBarcode,
              errorBuilder: (context, error) {
                return Center(
                  child: Container(
                    padding: const EdgeInsets.all(24),
                    margin: const EdgeInsets.all(32),
                    decoration: BoxDecoration(
                      color: ScrDeckTheme.bgCard,
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: ScrDeckTheme.amber),
                    ),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const Icon(Icons.videocam_off,
                            color: ScrDeckTheme.amber, size: 40),
                        const SizedBox(height: 12),
                        Text(
                          'CAMERA INITIALIZATION FAILED',
                          style: ScrDeckTheme.monoStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.w700,
                            color: ScrDeckTheme.amber,
                          ),
                        ),
                        const SizedBox(height: 8),
                        Text(
                          'Pastikan izin kamera telah diberikan di Pengaturan Perangkat.\n${error.errorDetails?.message ?? error.errorCode.name}',
                          textAlign: TextAlign.center,
                          style: ScrDeckTheme.monoStyle(
                              fontSize: 11, color: ScrDeckTheme.textMuted),
                        ),
                        const SizedBox(height: 16),
                        ElevatedButton(
                          style: ElevatedButton.styleFrom(
                            backgroundColor: ScrDeckTheme.amber,
                            foregroundColor: Colors.black,
                          ),
                          onPressed: () => Navigator.pop(context),
                          child: Text('TUTUP',
                              style: ScrDeckTheme.monoStyle(
                                  fontWeight: FontWeight.w700)),
                        ),
                      ],
                    ),
                  ),
                );
              },
            ),
          ),

          // 2. Tactical Reticle & Corner Brackets Overlay
          Positioned.fill(
            child: CustomPaint(
              painter: _ScannerReticlePainter(scanSize: scanSize),
            ),
          ),

          // 3. Top System Bar (Header)
          Positioned(
            top: MediaQuery.of(context).padding.top + 12,
            left: 16,
            right: 16,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
              decoration: BoxDecoration(
                color: Colors.black.withValues(alpha: 0.75),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: ScrDeckTheme.borderActive),
              ),
              child: Row(
                children: [
                  Container(
                    width: 8,
                    height: 8,
                    decoration: const BoxDecoration(
                      color: ScrDeckTheme.amber,
                      shape: BoxShape.circle,
                    ),
                  ),
                  const SizedBox(width: 8),
                  Text(
                    'SYS // OPTICAL QR PAIRING SCANNER',
                    style: ScrDeckTheme.monoStyle(
                      fontSize: 11,
                      fontWeight: FontWeight.w700,
                      color: ScrDeckTheme.amber,
                    ),
                  ),
                  const Spacer(),
                  // Torch Toggle
                  ValueListenableBuilder<MobileScannerState>(
                    valueListenable: _controller,
                    builder: (context, state, child) {
                      final isOn = state.torchState == TorchState.on;
                      return IconButton(
                        iconSize: 20,
                        padding: EdgeInsets.zero,
                        constraints: const BoxConstraints(),
                        icon: Icon(
                          isOn ? Icons.flash_on : Icons.flash_off,
                          color: isOn
                              ? ScrDeckTheme.amber
                              : ScrDeckTheme.textMuted,
                        ),
                        onPressed: () => _controller.toggleTorch(),
                      );
                    },
                  ),
                  const SizedBox(width: 14),
                  // Camera Flip
                  IconButton(
                    iconSize: 20,
                    padding: EdgeInsets.zero,
                    constraints: const BoxConstraints(),
                    icon: const Icon(Icons.flip_camera_ios,
                        color: ScrDeckTheme.textSecondary),
                    onPressed: () => _controller.switchCamera(),
                  ),
                  const SizedBox(width: 14),
                  // Close Button
                  IconButton(
                    iconSize: 20,
                    padding: EdgeInsets.zero,
                    constraints: const BoxConstraints(),
                    icon: const Icon(Icons.close, color: Colors.white),
                    onPressed: () => Navigator.pop(context),
                  ),
                ],
              ),
            ),
          ),

          // 4. Bottom Instructions & Guidance
          Positioned(
            bottom: MediaQuery.of(context).padding.bottom + 24,
            left: 20,
            right: 20,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  padding:
                      const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
                  decoration: BoxDecoration(
                    color: Colors.black.withValues(alpha: 0.8),
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: ScrDeckTheme.borderHairline),
                  ),
                  child: Column(
                    children: [
                      Text(
                        'ARAHKAN KAMERA KE QR CODE DI DESKTOP HOST',
                        textAlign: TextAlign.center,
                        style: ScrDeckTheme.monoStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.w700,
                          color: ScrDeckTheme.cyan,
                        ),
                      ),
                      const SizedBox(height: 4),
                      Text(
                        'FORMAT: scrdeck://connect?ip=...&pin=...',
                        style: ScrDeckTheme.monoStyle(
                          fontSize: 9,
                          color: ScrDeckTheme.textMuted,
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// Custom Painter to draw technical HUD corner brackets and center crosshair
class _ScannerReticlePainter extends CustomPainter {
  final double scanSize;

  const _ScannerReticlePainter({required this.scanSize});

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final rect =
        Rect.fromCenter(center: center, width: scanSize, height: scanSize);

    // 1. Dark semi-transparent scrim outside scan window
    final bgPaint = Paint()..color = Colors.black.withValues(alpha: 0.55);
    final fullPath = Path()
      ..addRect(Rect.fromLTWH(0, 0, size.width, size.height));
    final cutoutPath = Path()..addRect(rect);
    final scrimPath =
        Path.combine(PathOperation.difference, fullPath, cutoutPath);
    canvas.drawPath(scrimPath, bgPaint);

    // 2. Technical Hairline Border
    final borderPaint = Paint()
      ..color = const Color(0x33FFFFFF)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.0;
    canvas.drawRect(rect, borderPaint);

    // 3. Tactical Corner Brackets (Amber)
    final bracketPaint = Paint()
      ..color = ScrDeckTheme.amber
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3.0
      ..strokeCap = StrokeCap.square;

    const cornerLength = 24.0;

    // Top-Left
    canvas.drawLine(rect.topLeft, rect.topLeft + const Offset(cornerLength, 0),
        bracketPaint);
    canvas.drawLine(rect.topLeft, rect.topLeft + const Offset(0, cornerLength),
        bracketPaint);

    // Top-Right
    canvas.drawLine(rect.topRight,
        rect.topRight + const Offset(-cornerLength, 0), bracketPaint);
    canvas.drawLine(rect.topRight,
        rect.topRight + const Offset(0, cornerLength), bracketPaint);

    // Bottom-Left
    canvas.drawLine(rect.bottomLeft,
        rect.bottomLeft + const Offset(cornerLength, 0), bracketPaint);
    canvas.drawLine(rect.bottomLeft,
        rect.bottomLeft + const Offset(0, -cornerLength), bracketPaint);

    // Bottom-Right
    canvas.drawLine(rect.bottomRight,
        rect.bottomRight + const Offset(-cornerLength, 0), bracketPaint);
    canvas.drawLine(rect.bottomRight,
        rect.bottomRight + const Offset(0, -cornerLength), bracketPaint);

    // 4. Center Crosshair (+)
    final crossPaint = Paint()
      ..color = ScrDeckTheme.cyan.withValues(alpha: 0.6)
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5;

    const crossSize = 10.0;
    canvas.drawLine(center - const Offset(crossSize, 0),
        center + const Offset(crossSize, 0), crossPaint);
    canvas.drawLine(center - const Offset(0, crossSize),
        center + const Offset(0, crossSize), crossPaint);
  }

  @override
  bool shouldRepaint(covariant _ScannerReticlePainter oldDelegate) {
    return oldDelegate.scanSize != scanSize;
  }
}
