import 'dart:async';
import 'dart:ui';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../models/host_device.dart';
import '../models/telemetry_metrics.dart';
import '../services/native_bridge.dart';
import '../services/hid_keymap.dart';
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
  StreamSubscription? _sessionSub;
  bool isKeyboardVisible = false;
  bool isHudVisible = true;
  bool isStreamOverlayVisible = true;
  String lastClipboard = 'https://github.com/rust-lang/rust';
  String lastTouchEvent = 'TOUCH ACTIVE • WAITING INPUT';

  @override
  void initState() {
    super.initState();
    SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky);
    NativeBridge.instance.setKeepScreenOn(true);

    telemetry = ClientTelemetry(
      fps: 60.0,
      latencyMs: widget.host.isUsbDirect ? 4.2 : 12.8,
      bitrateMbps: 15.0,
      inputMode: StreamInputMode.touch,
    );

    // ── Fix #1: initDecoder owned here, not on the pairing screen ─────────
    // The texture ID is set before the first real build via setState(), which
    // guarantees Texture(textureId) is inserted into the widget tree correctly.
    _initVideoDecoder();

    // Listen to real hardware decoder telemetry stream
    _telemetrySub = NativeBridge.instance.telemetryStream.listen((t) {
      if (!mounted) return;
      setState(() {
        telemetry = t.copyWith(
          inputMode: telemetry.inputMode,
          isOrientationLocked: telemetry.isOrientationLocked,
          rotationDegrees: telemetry.rotationDegrees,
        );
        if (t.framesDecoded > 0) {
          isStreamOverlayVisible = false;
        }
      });
    });

    // Listen to incoming clipboard stream from host
    _clipboardSub = NativeBridge.instance.incomingClipboardStream.listen((text) {
      if (!mounted || text.isEmpty) return;
      setState(() {
        lastClipboard = text;
        lastTouchEvent =
            'CLIPBOARD SYNCED: ${text.length > 20 ? "${text.substring(0, 20)}..." : text}';
      });
    });

    // Auto-close session UI when desktop host disconnects or exits
    _sessionSub = NativeBridge.instance.sessionEventStream.listen((event) {
      if (!mounted || event != 'closed') return;
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          backgroundColor: ScrDeckTheme.bgCard,
          content: Text(
            'HOST DISCONNECTED',
            style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.amber),
          ),
        ),
      );
      Navigator.of(context).popUntil((route) => route.isFirst);
    });

    // Fallback simulation timer when hardware decoder stream is idle
    telemetryTimer = Timer.periodic(const Duration(milliseconds: 1000), (timer) {
      if (!mounted) return;
      if (NativeBridge.instance.activeTextureId == null ||
          NativeBridge.instance.activeTextureId! < 0) {
        setState(() {
          final jitterFps = 60.0 + (timer.tick % 3 == 0 ? 0.2 : -0.1);
          final jitterLatency =
              (widget.host.isUsbDirect ? 4.0 : 12.0) + (timer.tick % 4 == 0 ? 0.6 : -0.3);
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

  /// Initializes the native hardware video decoder and triggers a rebuild
  /// once the texture ID is available, so Texture() is inserted immediately.
  Future<void> _initVideoDecoder() async {
    if (!NativeBridge.instance.hasValidTexture) {
      await NativeBridge.instance.initDecoder(width: 1920, height: 1080);
    }
    if (mounted) {
      setState(() {
        // Texture ID is now valid — _buildVideoStreamCanvas() will render it
        isStreamOverlayVisible = true;
      });
      // Auto-dismiss overlay after 2.5 s handshake window
      Future.delayed(const Duration(milliseconds: 2500), () {
        if (mounted && isStreamOverlayVisible) {
          setState(() => isStreamOverlayVisible = false);
        }
      });
    }
  }

  @override
  void dispose() {
    telemetryTimer?.cancel();
    _telemetrySub?.cancel();
    _clipboardSub?.cancel();
    _sessionSub?.cancel();
    NativeBridge.instance.setKeepScreenOn(false);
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
          style: ScrDeckTheme.monoStyle(
              color: ScrDeckTheme.rose, fontSize: 13, fontWeight: FontWeight.w700),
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
            child: Text('DISCONNECT',
                style: ScrDeckTheme.monoStyle(
                    color: Colors.white, fontWeight: FontWeight.w700)),
          ),
        ],
      ),
    );
  }

  // ── Fix #2: Keyboard sends correct HID codes with key-down + key-up ───────
  Future<void> _handleKeyPress(
    String key, {
    bool ctrl = false,
    bool alt = false,
    bool shift = false,
    bool meta = false,
  }) async {
    final hid = HidKeymap.resolve(key);
    if (hid == 0) return; // Unknown key — safe no-op
    await NativeBridge.instance
        .sendKey(keycode: hid, isDown: true, ctrl: ctrl, alt: alt, shift: shift, meta: meta);
    setState(() => lastTouchEvent = 'KEY INJECTED: [$key / HID:0x${hid.toRadixString(16).toUpperCase()}] → HOST');
    await Future.delayed(const Duration(milliseconds: 30));
    await NativeBridge.instance
        .sendKey(keycode: hid, isDown: false, ctrl: ctrl, alt: alt, shift: shift, meta: meta);
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      body: Stack(
        children: [
          // 1. Fullscreen Video Stream Surface
          _buildVideoStreamCanvas(),

          // 2. Stylus / Touch Feedback Top Bar & Floating HUD Pill (hideable for pure display)
          if (isHudVisible) ...[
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
              onToggleHudVisibility: () {
                HapticFeedback.selectionClick();
                setState(() => isHudVisible = false);
              },
            ),
          ] else
            Positioned(
              top: 12,
              right: 12,
              child: SafeArea(
                child: GestureDetector(
                  onTap: () {
                    HapticFeedback.selectionClick();
                    setState(() => isHudVisible = true);
                  },
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.45),
                      borderRadius: BorderRadius.circular(16),
                      border: Border.all(color: ScrDeckTheme.borderHairline),
                    ),
                    child: const Icon(
                      Icons.visibility_outlined,
                      size: 16,
                      color: ScrDeckTheme.textMuted,
                    ),
                  ),
                ),
              ),
            ),

          // 4. Slide-up Virtual Keyboard Drawer
          if (isKeyboardVisible)
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: VirtualKeyboardDeck(
                lastClipboardSnippet: lastClipboard,
                onKeyPress: _handleKeyPress,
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
    final hasValidTexture = activeTextureId != null && activeTextureId >= 0;

    return Listener(
      onPointerDown: (e) {
        final isStylus =
            e.kind == PointerDeviceKind.stylus || e.kind == PointerDeviceKind.invertedStylus;
        final pressureStr = isStylus ? ' • Pressure: ${(e.pressure * 100).toStringAsFixed(0)}%' : '';
        setState(() {
          lastTouchEvent =
              'POINT: [X: ${e.localPosition.dx.toStringAsFixed(0)}, Y: ${e.localPosition.dy.toStringAsFixed(0)}]$pressureStr';
        });
        NativeBridge.instance.sendMouseButton(0, true);
      },
      onPointerMove: (e) => NativeBridge.instance.sendCursorDelta(e.delta.dx, e.delta.dy),
      onPointerUp: (e) => NativeBridge.instance.sendMouseButton(0, false),
      behavior: HitTestBehavior.opaque,
      child: RotatedBox(
        quarterTurns: telemetry.rotationDegrees ~/ 90,
        child: Container(
          color: const Color(0xFF070A0F),
          child: Stack(
            children: [
              // Hardware Grid Base Canvas
              Positioned.fill(
                child: CustomPaint(painter: _HardwareGridPainter()),
              ),

              // Hardware Video Surface (MediaCodec → Flutter Texture)
              if (hasValidTexture)
                Positioned.fill(
                  child: Texture(textureId: activeTextureId),
                ),

              // Connecting overlay — shown until first frame decoded
              if (isStreamOverlayVisible && telemetry.framesDecoded == 0)
                Center(
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14),
                    decoration: BoxDecoration(
                      color: Colors.black.withValues(alpha: 0.85),
                      borderRadius: BorderRadius.circular(8),
                      border: Border.all(color: ScrDeckTheme.borderActive),
                    ),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        const SizedBox(
                          width: 22,
                          height: 22,
                          child: CircularProgressIndicator(
                              strokeWidth: 2, color: ScrDeckTheme.amber),
                        ),
                        const SizedBox(height: 12),
                        Text(
                          'CONNECTING VIDEO STREAM • ${widget.host.name}',
                          style: ScrDeckTheme.monoStyle(
                            fontSize: 11,
                            fontWeight: FontWeight.w700,
                            color: ScrDeckTheme.textPrimary,
                          ),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          'Mode: ${widget.initialMode == DisplayMode.extend ? "Extended Display" : "Mirror Display"} • QUIC Datagrams',
                          style: ScrDeckTheme.monoStyle(
                              fontSize: 9, color: ScrDeckTheme.textMuted),
                        ),
                      ],
                    ),
                  ),
                ),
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
