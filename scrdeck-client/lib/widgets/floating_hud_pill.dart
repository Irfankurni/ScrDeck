import 'package:material_ui/material_ui.dart';
import '../models/telemetry_metrics.dart';
import '../theme/scrdeck_theme.dart';

/// Floating Pill HUD (Heads-Up Display) overlay for active fullscreen display streaming.
/// Semi-transparent, draggable, and can be snapped to edges.
///
/// Responsive: on screens narrower than 400 dp (phone portrait) the pill automatically
/// enters compact mode — showing only telemetry + KB toggle + EXIT — to avoid
/// horizontal overflow.
class FloatingHudPill extends StatefulWidget {
  final ClientTelemetry telemetry;
  final VoidCallback onToggleKeyboard;
  final VoidCallback onToggleStylusMode;
  final VoidCallback onRotateOrientation;
  final VoidCallback onDisconnect;
  final VoidCallback? onToggleHudVisibility;
  final bool isKeyboardVisible;

  const FloatingHudPill({
    super.key,
    required this.telemetry,
    required this.onToggleKeyboard,
    required this.onToggleStylusMode,
    required this.onRotateOrientation,
    required this.onDisconnect,
    this.onToggleHudVisibility,
    this.isKeyboardVisible = false,
  });

  @override
  State<FloatingHudPill> createState() => _FloatingHudPillState();
}

class _FloatingHudPillState extends State<FloatingHudPill> {
  Offset position = const Offset(20, 40);

  @override
  Widget build(BuildContext context) {
    final screenSize = MediaQuery.of(context).size;
    // Compact mode on phones ≤ 400 dp wide or when keyboard is open
    final isCompact = screenSize.width < 400 || widget.isKeyboardVisible;

    return Positioned(
      left: position.dx,
      top: position.dy,
      child: GestureDetector(
        onPanUpdate: (details) {
          setState(() {
            // Clamp to screen bounds — max width depends on compact vs full mode
            final maxX = screenSize.width - (isCompact ? 220.0 : 340.0);
            final newX = (position.dx + details.delta.dx).clamp(10.0, maxX);
            final newY = (position.dy + details.delta.dy).clamp(20.0, screenSize.height - 80.0);
            position = Offset(newX, newY);
          });
        },
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: screenSize.width - 32),
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            curve: Curves.easeOutCubic,
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: const Color(0xE60A0D14),
              borderRadius: BorderRadius.circular(24),
              border: Border.all(color: ScrDeckTheme.borderActive, width: 1.2),
              boxShadow: const [
                BoxShadow(
                  color: Colors.black87,
                  blurRadius: 18,
                  spreadRadius: 2,
                  offset: Offset(0, 4),
                ),
              ],
            ),
            child: SingleChildScrollView(
              scrollDirection: Axis.horizontal,
              child: Row(
                mainAxisSize: MainAxisSize.min,
              children: [
                // Drag Grip Handle
                const Icon(Icons.drag_indicator, size: 16, color: ScrDeckTheme.textDim),
                const SizedBox(width: 4),

                // Live Telemetry Readout
                _buildTelemetry(),
                const SizedBox(width: 8),

                // KB toggle — always shown
                _buildHudButton(
                  icon: Icons.keyboard_outlined,
                  label: 'KB',
                  isActive: widget.isKeyboardVisible,
                  activeColor: ScrDeckTheme.amber,
                  onTap: widget.onToggleKeyboard,
                ),
                const SizedBox(width: 4),

                // Stylus + Rotation — hidden in compact mode to save width
                if (!isCompact) ...[
                  _buildHudButton(
                    icon: widget.telemetry.inputMode == StreamInputMode.stylus
                        ? Icons.draw_outlined
                        : Icons.touch_app_outlined,
                    label: widget.telemetry.inputMode == StreamInputMode.stylus ? 'PEN' : 'TCH',
                    isActive: widget.telemetry.inputMode == StreamInputMode.stylus,
                    activeColor: ScrDeckTheme.cyan,
                    onTap: widget.onToggleStylusMode,
                  ),
                  const SizedBox(width: 4),
                  _buildHudButton(
                    icon: Icons.screen_rotation_outlined,
                    label: '${widget.telemetry.rotationDegrees}°',
                    isActive: false,
                    onTap: widget.onRotateOrientation,
                  ),
                  const SizedBox(width: 4),
                ],

                // Hide HUD button (hides FPS bar & touch banner)
                if (widget.onToggleHudVisibility != null) ...[
                  _buildHudButton(
                    icon: Icons.visibility_off_outlined,
                    label: 'HIDE',
                    isActive: false,
                    onTap: widget.onToggleHudVisibility!,
                  ),
                  const SizedBox(width: 4),
                ],

                // Disconnect — always shown
                _buildHudButton(
                  icon: Icons.power_settings_new,
                  label: 'EXIT',
                  isActive: false,
                  textColor: ScrDeckTheme.rose,
                  onTap: widget.onDisconnect,
                ),
              ],
            ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildTelemetry() {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
      decoration: BoxDecoration(
        color: Colors.black,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: ScrDeckTheme.borderHairline),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            width: 6,
            height: 6,
            decoration: const BoxDecoration(
              color: ScrDeckTheme.emerald,
              shape: BoxShape.circle,
              boxShadow: [
                BoxShadow(color: ScrDeckTheme.emerald, blurRadius: 4, spreadRadius: 1),
              ],
            ),
          ),
          const SizedBox(width: 6),
          Text(
            '${widget.telemetry.fps.toStringAsFixed(1)} FPS',
            style: ScrDeckTheme.monoStyle(
                fontSize: 11, fontWeight: FontWeight.w700, color: Colors.white),
          ),
          const SizedBox(width: 8),
          Text(
            '${widget.telemetry.latencyMs.toStringAsFixed(1)}ms',
            style: ScrDeckTheme.monoStyle(fontSize: 11, color: ScrDeckTheme.amber),
          ),
          const SizedBox(width: 8),
          Text(
            '${widget.telemetry.bitrateMbps.toStringAsFixed(1)}M',
            style: ScrDeckTheme.monoStyle(fontSize: 11, color: ScrDeckTheme.cyan),
          ),
        ],
      ),
    );
  }

  Widget _buildHudButton({
    required IconData icon,
    required String label,
    required VoidCallback onTap,
    bool isActive = false,
    Color activeColor = ScrDeckTheme.amber,
    Color? textColor,
  }) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: onTap,
        borderRadius: BorderRadius.circular(8),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 4),
          decoration: BoxDecoration(
            color: isActive ? activeColor.withValues(alpha: 0.18) : ScrDeckTheme.bgCardSub,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(
              color: isActive ? activeColor : ScrDeckTheme.borderHairline,
              width: 1,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(icon, size: 13,
                  color: isActive ? activeColor : (textColor ?? ScrDeckTheme.textSecondary)),
              const SizedBox(width: 3),
              Text(
                label,
                style: ScrDeckTheme.monoStyle(
                  fontSize: 10,
                  fontWeight: FontWeight.w700,
                  color: isActive ? activeColor : (textColor ?? ScrDeckTheme.textSecondary),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
