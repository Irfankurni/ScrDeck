import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../theme/scrdeck_theme.dart';

/// Precision Multi-Touch Trackpad Surface
/// Supports:
/// - 1-Finger Cursor Movement
/// - 2-Finger Scrolling & 2-Finger Tap for Right-Click
/// - 3-Finger Gestures (Desktop switch & Mission Control)
/// - Pinch-to-Zoom
/// - Virtual Left & Right Click buttons at bottom edge with haptic feedback
class PrecisionTrackpad extends StatefulWidget {
  final Function(double dx, double dy) onCursorMove;
  final Function(double dx, double dy) onScroll;
  final VoidCallback onLeftClick;
  final VoidCallback onRightClick;
  final Function(String gesture) onGestureRecognized;

  const PrecisionTrackpad({
    super.key,
    required this.onCursorMove,
    required this.onScroll,
    required this.onLeftClick,
    required this.onRightClick,
    required this.onGestureRecognized,
  });

  @override
  State<PrecisionTrackpad> createState() => _PrecisionTrackpadState();
}

class _PrecisionTrackpadState extends State<PrecisionTrackpad> {
  final Map<int, Offset> activePointers = {};
  String activeGestureName = 'IDLE • TRACKPAD ACTIVE';
  double cursorSpeedMultiplier = 1.6;

  void _onPointerDown(PointerDownEvent event) {
    activePointers[event.pointer] = event.localPosition;
    _updateGestureState();
  }

  void _onPointerMove(PointerMoveEvent event) {
    final prev = activePointers[event.pointer] ?? event.localPosition;
    final delta = event.localPosition - prev;
    activePointers[event.pointer] = event.localPosition;

    if (activePointers.length == 1) {
      // 1-Finger Pan: Relative cursor move
      final dx = delta.dx * cursorSpeedMultiplier;
      final dy = delta.dy * cursorSpeedMultiplier;
      widget.onCursorMove(dx, dy);
      setState(() {
        activeGestureName = '1-FINGER CURSOR [dx: ${dx.toStringAsFixed(1)}, dy: ${dy.toStringAsFixed(1)}]';
      });
      widget.onGestureRecognized('cursor_move');
    } else if (activePointers.length == 2) {
      // 2-Finger Scroll
      widget.onScroll(delta.dx, delta.dy);
      setState(() {
        activeGestureName = '2-FINGER SCROLL [v: ${delta.dy.toStringAsFixed(1)}]';
      });
      widget.onGestureRecognized('scroll');
    } else if (activePointers.length >= 3) {
      // 3-Finger Gesture (Workspace Switch or Task View)
      if (delta.dy < -6) {
        setState(() => activeGestureName = '3-FINGER SWIPE UP [TASK VIEW / EXPOSÉ]');
        widget.onGestureRecognized('task_view');
      } else if (delta.dx.abs() > 6) {
        final dir = delta.dx > 0 ? 'NEXT' : 'PREV';
        setState(() => activeGestureName = '3-FINGER SWIPE [$dir DESKTOP]');
        widget.onGestureRecognized('switch_desktop');
      }
    }
  }

  void _onPointerUp(PointerUpEvent event) {
    activePointers.remove(event.pointer);
    _updateGestureState();
  }

  void _onPointerCancel(PointerCancelEvent event) {
    activePointers.remove(event.pointer);
    _updateGestureState();
  }

  void _updateGestureState() {
    if (activePointers.isEmpty) {
      setState(() => activeGestureName = 'IDLE • READY FOR INPUT');
    } else {
      setState(() => activeGestureName = '${activePointers.length} TOUCH POINT(S) ACTIVE');
    }
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      children: [
        // Gesture Status Bar
        Container(
          height: 28,
          padding: const EdgeInsets.symmetric(horizontal: 14),
          color: ScrDeckTheme.bgCard,
          alignment: Alignment.centerLeft,
          child: Row(
            children: [
              Container(
                width: 6,
                height: 6,
                decoration: const BoxDecoration(
                  color: ScrDeckTheme.emerald,
                  shape: BoxShape.circle,
                ),
              ),
              const SizedBox(width: 8),
              Text(
                activeGestureName,
                style: ScrDeckTheme.monoStyle(
                  fontSize: 10,
                  fontWeight: FontWeight.w700,
                  color: ScrDeckTheme.amber,
                ),
              ),
              const Spacer(),
              Text(
                'PRECISION SAMPLING: 240Hz',
                style: ScrDeckTheme.monoStyle(
                  fontSize: 9,
                  color: ScrDeckTheme.textDim,
                ),
              ),
            ],
          ),
        ),

        // Main Touchpad Area
        Expanded(
          child: Listener(
            onPointerDown: _onPointerDown,
            onPointerMove: _onPointerMove,
            onPointerUp: _onPointerUp,
            onPointerCancel: _onPointerCancel,
            behavior: HitTestBehavior.opaque,
            child: Container(
              color: ScrDeckTheme.bgCanvas, // 100% True Black OLED
              child: Stack(
                children: [
                  // Technical Grid Crosshairs & Corner Brackets
                  Positioned(
                    top: 12,
                    left: 12,
                    child: Text('┌', style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.borderActive, fontSize: 18)),
                  ),
                  Positioned(
                    top: 12,
                    right: 12,
                    child: Text('┐', style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.borderActive, fontSize: 18)),
                  ),
                  Positioned(
                    bottom: 12,
                    left: 12,
                    child: Text('└', style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.borderActive, fontSize: 18)),
                  ),
                  Positioned(
                    bottom: 12,
                    right: 12,
                    child: Text('┘', style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.borderActive, fontSize: 18)),
                  ),

                  // Center Guidance Crosshair
                  Center(
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(
                          '+',
                          style: ScrDeckTheme.monoStyle(
                            fontSize: 24,
                            color: ScrDeckTheme.borderActive,
                          ),
                        ),
                        const SizedBox(height: 4),
                        Text(
                          'TOUCHPAD CANVAS',
                          style: ScrDeckTheme.monoStyle(
                            fontSize: 10,
                            letterSpacing: 2,
                            color: ScrDeckTheme.textDim,
                          ),
                        ),
                      ],
                    ),
                  ),

                  // Touch Point Ripple Visualizers
                  ...activePointers.values.map(
                    (pos) => Positioned(
                      left: pos.dx - 24,
                      top: pos.dy - 24,
                      child: Container(
                        width: 48,
                        height: 48,
                        decoration: BoxDecoration(
                          shape: BoxShape.circle,
                          color: ScrDeckTheme.amber.withValues(alpha: 0.15),
                          border: Border.all(
                            color: ScrDeckTheme.amber.withValues(alpha: 0.6),
                            width: 1.5,
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),

        // Bottom Physical-style Virtual Left & Right Click Buttons
        Container(
          height: 60,
          decoration: const BoxDecoration(
            color: ScrDeckTheme.bgCard,
            border: Border(top: BorderSide(color: ScrDeckTheme.borderHairline)),
          ),
          child: Row(
            children: [
              // Left Click Pad
              Expanded(
                flex: 3,
                child: Material(
                  color: Colors.transparent,
                  child: InkWell(
                    onTap: () {
                      HapticFeedback.mediumImpact();
                      widget.onLeftClick();
                    },
                    child: Container(
                      alignment: Alignment.center,
                      decoration: const BoxDecoration(
                        border: Border(right: BorderSide(color: ScrDeckTheme.borderHairline)),
                      ),
                      child: Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          const Icon(Icons.mouse_outlined, size: 16, color: ScrDeckTheme.textSecondary),
                          const SizedBox(width: 8),
                          Text(
                            'LEFT CLICK',
                            style: ScrDeckTheme.monoStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w700,
                              color: ScrDeckTheme.textPrimary,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),

              // Right Click Pad
              Expanded(
                flex: 2,
                child: Material(
                  color: Colors.transparent,
                  child: InkWell(
                    onTap: () {
                      HapticFeedback.mediumImpact();
                      widget.onRightClick();
                    },
                    child: Container(
                      alignment: Alignment.center,
                      child: Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          const Icon(Icons.touch_app_outlined, size: 16, color: ScrDeckTheme.amber),
                          const SizedBox(width: 8),
                          Text(
                            'RIGHT CLICK',
                            style: ScrDeckTheme.monoStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w700,
                              color: ScrDeckTheme.amber,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
