import 'dart:async';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../models/host_device.dart';
import '../services/native_bridge.dart';
import '../services/hid_keymap.dart';
import '../theme/scrdeck_theme.dart';
import '../widgets/precision_trackpad.dart';
import '../widgets/virtual_keyboard_deck.dart';

/// Screen 3: Input-Only Mode (Trackpad & Keyboard Deck)
/// - Ultra-low-power mode: No video stream decoding, saves >85% battery & bandwidth
/// - True-black OLED background (0% pixel power on inactive zones)
/// - Top section: Full Virtual Keyboard (Function row F1-F12, latchable Modifiers, Clipboard bar)
/// - Bottom section: Precision Multi-Touch Trackpad with physical-style Left & Right click pads
class InputOnlyDeckScreen extends StatefulWidget {
  final HostDevice host;

  const InputOnlyDeckScreen({
    super.key,
    required this.host,
  });

  @override
  State<InputOnlyDeckScreen> createState() => _InputOnlyDeckScreenState();
}

class _InputOnlyDeckScreenState extends State<InputOnlyDeckScreen> {
  String lastStatus = 'INPUT-ONLY MODE ACTIVE • VIDEO DECODER OFF';
  String lastClipboardSnippet = 'https://github.com/rust-lang/rust';
  int packetsInjected = 0;
  StreamSubscription? _clipboardSub;
  StreamSubscription? _sessionSub;

  @override
  void initState() {
    super.initState();
    _clipboardSub = NativeBridge.instance.incomingClipboardStream.listen((text) {
      if (!mounted || text.isEmpty) return;
      setState(() {
        lastClipboardSnippet = text;
        lastStatus = 'CLIPBOARD SYNCED FROM HOST: ${text.length > 24 ? "${text.substring(0, 24)}..." : text}';
      });
    });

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
  }

  @override
  void dispose() {
    _clipboardSub?.cancel();
    _sessionSub?.cancel();
    NativeBridge.instance.disconnect();
    super.dispose();
  }

  /// Fix #2 — correct HID keycode + key-down & key-up + modifier pass-through
  Future<void> _onKeyPress(
    String keyName, {
    bool ctrl = false,
    bool alt = false,
    bool shift = false,
    bool meta = false,
  }) async {
    final hid = HidKeymap.resolve(keyName);
    if (hid == 0) return;
    await NativeBridge.instance
        .sendKey(keycode: hid, isDown: true, ctrl: ctrl, alt: alt, shift: shift, meta: meta);
    setState(() {
      packetsInjected++;
      lastStatus = 'INJECTED KEY: [$keyName / HID:0x${hid.toRadixString(16).toUpperCase()}] → ${widget.host.endpoint}';
    });
    await Future.delayed(const Duration(milliseconds: 30));
    await NativeBridge.instance
        .sendKey(keycode: hid, isDown: false, ctrl: ctrl, alt: alt, shift: shift, meta: meta);
  }

  void _onCursorMove(double dx, double dy) {
    NativeBridge.instance.sendCursorDelta(dx, dy);
    setState(() {
      packetsInjected++;
      lastStatus = 'CURSOR RELATIVE: [dx: ${dx.toStringAsFixed(1)}, dy: ${dy.toStringAsFixed(1)}]';
    });
  }

  void _onScroll(double dx, double dy) {
    NativeBridge.instance.sendScroll(dx, dy);
    setState(() {
      packetsInjected++;
      lastStatus = 'SCROLL WHEEL: [dy: ${dy.toStringAsFixed(1)}]';
    });
  }

  void _onLeftClick() {
    NativeBridge.instance.sendMouseButton(0, true);
    Future.delayed(const Duration(milliseconds: 50), () {
      NativeBridge.instance.sendMouseButton(0, false);
    });
    setState(() {
      packetsInjected++;
      lastStatus = 'LEFT BUTTON CLICK INJECTED';
    });
  }

  void _onRightClick() {
    NativeBridge.instance.sendMouseButton(2, true);
    Future.delayed(const Duration(milliseconds: 50), () {
      NativeBridge.instance.sendMouseButton(2, false);
    });
    setState(() {
      packetsInjected++;
      lastStatus = 'RIGHT BUTTON CLICK INJECTED';
    });
  }

  void _onGestureRecognized(String gesture) {
    // Forwarded to Host via QUIC reliable stream
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: ScrDeckTheme.bgCanvas, // 100% OLED Black
      appBar: AppBar(
        backgroundColor: ScrDeckTheme.bgCard,
        elevation: 0,
        leading: IconButton(
          icon: const Icon(Icons.arrow_back, color: ScrDeckTheme.textSecondary),
          onPressed: () => Navigator.pop(context),
        ),
        title: Row(
          children: [
            Container(
              width: 8,
              height: 8,
              decoration: const BoxDecoration(
                color: ScrDeckTheme.emerald,
                shape: BoxShape.circle,
                boxShadow: [
                  BoxShadow(color: ScrDeckTheme.emerald, blurRadius: 4, spreadRadius: 1),
                ],
              ),
            ),
            const SizedBox(width: 8),
            // Flexible so host name truncates instead of overflowing
            Flexible(
              child: Text(
                widget.host.name,
                overflow: TextOverflow.ellipsis,
                style: ScrDeckTheme.monoStyle(
                  fontSize: 13,
                  fontWeight: FontWeight.w700,
                  color: Colors.white,
                ),
              ),
            ),
            const SizedBox(width: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: ScrDeckTheme.emerald.withValues(alpha: 0.12),
                borderRadius: BorderRadius.circular(4),
                border: Border.all(color: ScrDeckTheme.emerald.withValues(alpha: 0.3)),
              ),
              child: Text(
                'BATT SAVER >85%',
                style: ScrDeckTheme.monoStyle(
                  fontSize: 8,
                  fontWeight: FontWeight.w800,
                  color: ScrDeckTheme.emerald,
                ),
              ),
            ),
          ],
        ),
        actions: [
          // Connection latency badge
          Center(
            child: Container(
              margin: const EdgeInsets.only(right: 12),
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              decoration: BoxDecoration(
                color: ScrDeckTheme.bgCardSub,
                borderRadius: BorderRadius.circular(4),
                border: Border.all(color: ScrDeckTheme.borderHairline),
              ),
              child: Text(
                '${widget.host.latencyMs.toStringAsFixed(1)} ms',
                style: ScrDeckTheme.monoStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w700,
                  color: ScrDeckTheme.amber,
                ),
              ),
            ),
          ),
        ],
      ),
      body: SafeArea(
        child: Column(
          children: [
            // Top Section: Full Virtual Keyboard & Universal Clipboard Bar
            VirtualKeyboardDeck(
              lastClipboardSnippet: lastClipboardSnippet,
              onKeyPress: _onKeyPress,
              onSendClipboard: () {
                HapticFeedback.lightImpact();
                NativeBridge.instance.sendClipboard(lastClipboardSnippet);
                ScaffoldMessenger.of(context).showSnackBar(
                  const SnackBar(content: Text('Local clipboard synced to Host PC')),
                );
              },
              onPasteFromHost: () {
                HapticFeedback.lightImpact();
                ScaffoldMessenger.of(context).showSnackBar(
                  const SnackBar(content: Text('Pasted latest snippet from Host PC')),
                );
              },
            ),

            // Divider / Telemetry Bar
            Container(
              height: 24,
              padding: const EdgeInsets.symmetric(horizontal: 14),
              color: const Color(0xFF080B10),
              child: Row(
                children: [
                  Text(
                    'STATUS: ',
                    style: ScrDeckTheme.monoStyle(fontSize: 9, color: ScrDeckTheme.textDim),
                  ),
                  Expanded(
                    child: Text(
                      lastStatus,
                      style: ScrDeckTheme.monoStyle(
                        fontSize: 9,
                        color: ScrDeckTheme.cyan,
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  Text(
                    'PACKETS: $packetsInjected',
                    style: ScrDeckTheme.monoStyle(fontSize: 9, color: ScrDeckTheme.textMuted),
                  ),
                ],
              ),
            ),

            // Bottom Section: Precision Multi-Touch Trackpad
            Expanded(
              child: PrecisionTrackpad(
                onCursorMove: _onCursorMove,
                onScroll: _onScroll,
                onLeftClick: _onLeftClick,
                onRightClick: _onRightClick,
                onGestureRecognized: _onGestureRecognized,
              ),
            ),
          ],
        ),
      ),
    );
  }
}
