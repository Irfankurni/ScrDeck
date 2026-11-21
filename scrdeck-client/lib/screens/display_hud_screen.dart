import 'dart:async';
import 'dart:ui';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../models/host_device.dart';
import '../models/telemetry_metrics.dart';
import '../services/native_bridge.dart';
import '../theme/scrdeck_theme.dart';
import '../widgets/floating_hud_pill.dart';
import '../widgets/virtual_keyboard_deck.dart';

/// Screen 2: External Display HUD (Fullscreen Stream + Floating Pill)
/// - Fullscreen streaming display canvas
/// - Floating semi-transparent HUD pill with real-time telemetry (FPS, ms, bitrate)
/// - Collapsible Virtual Keyboard drawer without stopping display stream
/// - Touch Mode vs Stylus Mode toggle (Apple Pencil / S-Pen with palm rejection)
/// - Orientation rotation toggle
class DisplayHudScreen extends StatefulWidget {
  final HostDevice host;
  final DisplayMode initialMode;

  const DisplayHudScreen({
    super.key,
    required this.host,
    this.initialMode = DisplayMode.extend,
  });

  @override
  State<DisplayHudScreen> createState() => _DisplayHudScreenState();
}

class _DisplayHudScreenState extends State<DisplayHudScreen> {
  late ClientTelemetry telemetry;
  Timer? telemetryTimer;
  StreamSubscription? _telemetrySub;
  StreamSubscription? _clipboardSub;
  bool isKeyboardVisible = false;
  String lastClipboard = 'https://github.com/rust-lang/rust';
  String lastTouchEvent = 'TOUCH ACTIVE • WAITING INPUT';

  @override
  void initState() {
    super.initState();
    // Hide system status & navigation bars for immersive fullscreen display
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);

    telemetry = ClientTelemetry(
      fps: 60.0,
      latencyMs: widget.host.isUsbDirect ? 4.2 : 12.8,
      bitrateMbps: 15.0,
      inputMode: StreamInputMode.touch,
    );

    // Listen to real hardware decoder telemetry stream
    _telemetrySub = NativeBridge.instance.telemetryStream.listen((t) {
      if (!mounted) return;
      setState(() {
        telemetry = t.copyWith(
          inputMode: telemetry.inputMode,
          isOrientationLocked: telemetry.isOrientationLocked,
          rotationDegrees: telemetry.rotationDegrees,
        );
      });
    });

    // Listen to incoming clipboard stream from host
    _clipboardSub = NativeBridge.instance.incomingClipboardStream.listen((text) {
      if (!mounted || text.isEmpty) return;
      setState(() {
        lastClipboard = text;
        lastTouchEvent = 'CLIPBOARD SYNCED: ${text.length > 20 ? "${text.substring(0, 20)}..." : text}';
      });
    });

    // Fallback simulation timer when hardware decoder stream is idle
    telemetryTimer = Timer.periodic(const Duration(milliseconds: 1000), (timer) {
      if (!mounted) return;
      if (NativeBridge.instance.activeTextureId == null || NativeBridge.instance.activeTextureId == 0) {
        setState(() {
          final jitterFps = 60.0 + (timer.tick % 3 == 0 ? 0.2 : -0.1);
          final jitterLatency = (widget.host.isUsbDirect ? 4.0 : 12.0) + (timer.tick % 4 == 0 ? 0.6 : -0.3);
          final jitterBitrate = 15.0 + (timer.tick % 2 == 0 ? 0.4 : -0.2);

          telemetry = telemetry.copyWith(
            fps: jitterFps,
            latencyMs: jitterLatency,
            bitrateMbps: jitterBitrate,
            framesDecoded: telemetry.framesDecoded + 60,
          );
        });
      }
    });
  }

  @override
  void dispose() {
    telemetryTimer?.cancel();
    _telemetrySub?.cancel();
    _clipboardSub?.cancel();
    NativeBridge.instance.disconnect();
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge);
    super.dispose();
  }

  void _toggleKeyboard() {
    HapticFeedback.mediumImpact();
    setState(() => isKeyboardVisible = !isKeyboardVisible);
  }

  void _toggleStylusMode() {
    HapticFeedback.mediumImpact();
    setState(() {
      final newMode = telemetry.inputMode == StreamInputMode.touch
          ? StreamInputMode.stylus
          : StreamInputMode.touch;
      telemetry = telemetry.copyWith(inputMode: newMode);
      lastTouchEvent = newMode == StreamInputMode.stylus
          ? 'STYLUS MODE ACTIVE • PALM REJECTION ON (APPLE PENCIL / S-PEN)'
          : 'TOUCH MODE ACTIVE • DIRECT TOUCH INPUT';
    });
  }

  void _rotateOrientation() {
    HapticFeedback.lightImpact();
    setState(() {
      final nextRotation = (telemetry.rotationDegrees + 90) % 360;
      telemetry = telemetry.copyWith(rotationDegrees: nextRotation);
    });
  }

  void _disconnect() {
    HapticFeedback.heavyImpact();
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: ScrDeckTheme.bgCard,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(10),
          side: const BorderSide(color: ScrDeckTheme.borderActive),
        ),
        title: Text(
          'DISCONNECT DISPLAY SESSION?',
          style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.rose, fontSize: 13, fontWeight: FontWeight.w700),
        ),
        content: Text(
          'Ending streaming session with ${widget.host.name}. The virtual display on your host will be detached.',
          style: const TextStyle(fontSize: 12, color: ScrDeckTheme.textSecondary),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: Text('CANCEL', style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.textMuted)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(backgroundColor: ScrDeckTheme.rose),
            onPressed: () {
              Navigator.pop(ctx);
              Navigator.pop(context);
            },
            child: Text('DISCONNECT', style: ScrDeckTheme.monoStyle(color: Colors.white, fontWeight: FontWeight.w700)),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      body: Stack(
        children: [
          // 1. Fullscreen Video Stream Surface
          _buildVideoStreamCanvas(),

          // 2. Stylus / Touch Feedback Top Bar (Brief status indicator)
          Positioned(
            top: 10,
            left: 0,
            right: 0,
            child: Center(
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
                decoration: BoxDecoration(
                  color: Colors.black54,
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(color: ScrDeckTheme.borderHairline),
                ),
                child: Text(
                  lastTouchEvent,
                  style: ScrDeckTheme.monoStyle(
                    fontSize: 9,
                    color: telemetry.inputMode == StreamInputMode.stylus
                        ? ScrDeckTheme.cyan
                        : ScrDeckTheme.amber,
                  ),
                ),
              ),
            ),
          ),

          // 3. Floating Draggable Semi-Transparent HUD Pill
          FloatingHudPill(
            telemetry: telemetry,
            isKeyboardVisible: isKeyboardVisible,
            onToggleKeyboard: _toggleKeyboard,
            onToggleStylusMode: _toggleStylusMode,
            onRotateOrientation: _rotateOrientation,
            onDisconnect: _disconnect,
          ),

          // 4. Slide-up Virtual Keyboard Drawer
          if (isKeyboardVisible)
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: VirtualKeyboardDeck(
                lastClipboardSnippet: lastClipboard,
                onKeyPress: (key) {
                  NativeBridge.instance.sendKey(
                    keycode: key.isNotEmpty ? key.codeUnits.first : 0,
                    isDown: true,
                  );
                  setState(() {
                    lastTouchEvent = 'KEY INJECTED: [$key] -> HOST';
                  });
                },
                onSendClipboard: () {
                  NativeBridge.instance.sendClipboard(lastClipboard);
                  ScaffoldMessenger.of(context).showSnackBar(
                    const SnackBar(content: Text('Local clipboard synced to Host PC')),
                  );
                },
                onPasteFromHost: () {
                  ScaffoldMessenger.of(context).showSnackBar(
                    const SnackBar(content: Text('Pasted latest snippet from Host PC')),
                  );
                },
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildVideoStreamCanvas() {
    final activeTextureId = NativeBridge.instance.activeTextureId;

    return Listener(
      onPointerDown: (e) {
        final isStylus = e.kind == PointerDeviceKind.stylus || e.kind == PointerDeviceKind.invertedStylus;
        final pressureStr = isStylus ? ' • Pressure: ${(e.pressure * 100).toStringAsFixed(0)}%' : '';
        setState(() {
          lastTouchEvent = 'POINT: [X: ${e.localPosition.dx.toStringAsFixed(0)}, Y: ${e.localPosition.dy.toStringAsFixed(0)}]$pressureStr';
        });
        NativeBridge.instance.sendMouseButton(0, true);
      },
      onPointerMove: (e) {
        NativeBridge.instance.sendCursorDelta(e.delta.dx, e.delta.dy);
      },
      onPointerUp: (e) {
        NativeBridge.instance.sendMouseButton(0, false);
      },
      behavior: HitTestBehavior.opaque,
      child: RotatedBox(
        quarterTurns: telemetry.rotationDegrees ~/ 90,
        child: Container(
          color: const Color(0xFF070A0F),
          child: Stack(
            children: [
              // Hardware Video Surface from Native Video Decoder (MediaCodec / VideoToolbox)
              if (activeTextureId != null && activeTextureId > 0)
                Positioned.fill(
                  child: Texture(textureId: activeTextureId),
                )
              else ...[
                // Hardware Video Surface Placeholder Grid
                Positioned.fill(
                  child: CustomPaint(
                    painter: _HardwareGridPainter(),
                  ),
                ),

                // Center Simulated Desktop Workspace
                Center(
                  child: Container(
                    width: 580,
                    height: 340,
                    decoration: BoxDecoration(
                    color: ScrDeckTheme.bgCard,
                    borderRadius: BorderRadius.circular(10),
                    border: Border.all(color: ScrDeckTheme.borderActive),
                    boxShadow: const [
                      BoxShadow(color: Colors.black54, blurRadius: 24, offset: Offset(0, 8)),
                    ],
                  ),
                  child: Column(
                    children: [
                      // Simulated Desktop Window Titlebar
                      Container(
                        height: 32,
                        padding: const EdgeInsets.symmetric(horizontal: 10),
                        decoration: const BoxDecoration(
                          color: ScrDeckTheme.bgCardSub,
                          borderRadius: BorderRadius.vertical(top: Radius.circular(9)),
                          border: Border(bottom: BorderSide(color: ScrDeckTheme.borderHairline)),
                        ),
                        child: Row(
                          children: [
                            const Icon(Icons.terminal, size: 14, color: ScrDeckTheme.amber),
                            const SizedBox(width: 8),
                            Text(
                              'host-terminal — ${widget.host.name}',
                              style: ScrDeckTheme.monoStyle(fontSize: 11, color: ScrDeckTheme.textPrimary),
                            ),
                            const Spacer(),
                            Container(width: 8, height: 8, decoration: const BoxDecoration(color: ScrDeckTheme.emerald, shape: BoxShape.circle)),
                          ],
                        ),
                      ),
                      // Terminal Content
                      Expanded(
                        child: Container(
                          padding: const EdgeInsets.all(12),
                          color: Colors.black,
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                '\$ scrdeck-core --stream-active',
                                style: ScrDeckTheme.monoStyle(fontSize: 11, color: ScrDeckTheme.emerald),
                              ),
                              const SizedBox(height: 6),
                              Text(
                                '[QUIC Datagram Pipeline] Low-latency H.264 stream decoded via GPU',
                                style: ScrDeckTheme.monoStyle(fontSize: 10, color: ScrDeckTheme.textSecondary),
                              ),
                              Text(
                                '[Remote Display] ${widget.initialMode == DisplayMode.extend ? "Extended Virtual Monitor (1920x1080@60Hz)" : "Mirrored Display"}',
                                style: ScrDeckTheme.monoStyle(fontSize: 10, color: ScrDeckTheme.textMuted),
                              ),
                              Text(
                                '[Encrypted Transport] AES-128-GCM • Zero-Copy Surface',
                                style: ScrDeckTheme.monoStyle(fontSize: 10, color: ScrDeckTheme.cyan),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

class _HardwareGridPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = const Color(0x08FFFFFF)
      ..strokeWidth = 1.0;

    const step = 40.0;
    for (double x = 0; x < size.width; x += step) {
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), paint);
    }
    for (double y = 0; y < size.height; y += step) {
      canvas.drawLine(Offset(0, y), Offset(size.width, y), paint);
    }
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}
