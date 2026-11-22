import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../services/hid_keymap.dart';
import '../theme/scrdeck_theme.dart';

/// Full-featured Hardware-Styled Virtual Keyboard Deck.
///
/// Responsive layout: uses LayoutBuilder to scale key widths proportionally
/// to available width, and Wrap for the modifier/nav row so it flows on small
/// screens without overflowing.
///
/// Key mapping: all key labels are resolved to USB HID Usage IDs via [HidKeymap]
/// before being forwarded to the native bridge. The callback [onKeyPress] carries
/// the full modifier state so the caller can wire ctrl/alt/shift/meta correctly.
class VirtualKeyboardDeck extends StatefulWidget {
  /// Called when a non-modifier key is tapped.
  /// [key] is the display label; modifier booleans reflect the current latch state.
  final Future<void> Function(
    String keyName, {
    bool ctrl,
    bool alt,
    bool shift,
    bool meta,
  }) onKeyPress;
  final VoidCallback onSendClipboard;
  final VoidCallback onPasteFromHost;
  final String lastClipboardSnippet;

  const VirtualKeyboardDeck({
    super.key,
    required this.onKeyPress,
    required this.onSendClipboard,
    required this.onPasteFromHost,
    this.lastClipboardSnippet = 'https://github.com/rust-lang/rust',
  });

  @override
  State<VirtualKeyboardDeck> createState() => _VirtualKeyboardDeckState();
}

class _VirtualKeyboardDeckState extends State<VirtualKeyboardDeck> {
  // Latch states for modifier keys
  bool isCtrlActive = false;
  bool isAltActive = false;
  bool isShiftActive = false;
  bool isCmdActive = false;
  bool isPrivacyMuted = false;

  void _handleKeyTap(String key) {
    HapticFeedback.lightImpact();

    // Toggle modifier latches
    if (key == 'CTRL') {
      setState(() => isCtrlActive = !isCtrlActive);
      return; // Modifiers are stateful — don't fire onKeyPress
    } else if (key == 'ALT') {
      setState(() => isAltActive = !isAltActive);
      return;
    } else if (key == 'SHIFT') {
      setState(() => isShiftActive = !isShiftActive);
      return;
    } else if (key == 'CMD/WIN') {
      setState(() => isCmdActive = !isCmdActive);
      return;
    }

    // Fire key with current modifier state; auto-clear one-shot modifiers after use
    widget.onKeyPress(
      key,
      ctrl: isCtrlActive,
      alt: isAltActive,
      shift: isShiftActive,
      meta: isCmdActive,
    );

    // Auto-unlatch after use (single-shot behaviour like a real keyboard)
    if (isCtrlActive || isAltActive || isShiftActive || isCmdActive) {
      setState(() {
        isCtrlActive = false;
        isAltActive = false;
        isShiftActive = false;
        isCmdActive = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        // Scale factor: 420 dp = reference tablet width; clamp for phone portrait
        final scale = (constraints.maxWidth / 420).clamp(0.60, 1.0);
        return _buildLayout(scale);
      },
    );
  }

  Widget _buildLayout(double scale) {
    return Container(
      decoration: const BoxDecoration(
        color: ScrDeckTheme.bgCard,
        border: Border(top: BorderSide(color: ScrDeckTheme.borderHairline)),
      ),
      padding: EdgeInsets.symmetric(
        horizontal: (12 * scale).roundToDouble(),
        vertical: (8 * scale).roundToDouble(),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          // Row 1: Universal Clipboard Bar
          _buildClipboardBar(scale),
          SizedBox(height: (8 * scale).roundToDouble()),

          // Row 2: Function Keys (Esc, Tab, F1–F12) — horizontally scrollable
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Row(
              children: [
                _buildKeycap('ESC', scale: scale, baseWidth: 50, color: ScrDeckTheme.amber),
                _buildKeycap('TAB', scale: scale, baseWidth: 50),
                SizedBox(width: (8 * scale).roundToDouble()),
                for (int i = 1; i <= 12; i++) ...[
                  _buildKeycap('F$i', scale: scale, baseWidth: 44),
                  if (i % 4 == 0 && i != 12) SizedBox(width: (6 * scale).roundToDouble()),
                ],
              ],
            ),
          ),
          SizedBox(height: (6 * scale).roundToDouble()),

          // Row 3: Modifiers, Spacebar, Arrow keys — Wrap for small screens
          _buildModifierNavRow(scale),
        ],
      ),
    );
  }

  /// Modifier + spacebar + nav keys row using Wrap to avoid overflow on phones.
  Widget _buildModifierNavRow(double scale) {
    return Wrap(
      spacing: (4 * scale).roundToDouble(),
      runSpacing: (4 * scale).roundToDouble(),
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        _buildModifierKey('CTRL', isCtrlActive, scale),
        _buildModifierKey('ALT', isAltActive, scale),
        _buildModifierKey('SHIFT', isShiftActive, scale),
        _buildModifierKey('CMD/WIN', isCmdActive, scale),

        // Spacebar — expands in a Row only if space allows; use fixed width in Wrap
        _buildKeycap('SPACE', scale: scale, baseWidth: 120),

        _buildKeycap('←', scale: scale, baseWidth: 40),
        _buildKeycap('↑', scale: scale, baseWidth: 40),
        _buildKeycap('↓', scale: scale, baseWidth: 40),
        _buildKeycap('→', scale: scale, baseWidth: 40),
        _buildKeycap('BKSP', scale: scale, baseWidth: 54, color: ScrDeckTheme.rose),
        _buildKeycap('ENTER', scale: scale, baseWidth: 62, color: ScrDeckTheme.emerald),
      ],
    );
  }

  Widget _buildClipboardBar(double scale) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        color: ScrDeckTheme.bgCardSub,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: ScrDeckTheme.borderHairline),
      ),
      child: Row(
        children: [
          // Clipboard Tag
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
            decoration: BoxDecoration(
              color: ScrDeckTheme.indigo.withValues(alpha: 0.15),
              borderRadius: BorderRadius.circular(4),
              border: Border.all(color: ScrDeckTheme.indigo.withValues(alpha: 0.3)),
            ),
            child: Text(
              scale < 0.80 ? 'CLIP' : 'UNIVERSAL CLIPBOARD',
              style: ScrDeckTheme.monoStyle(
                fontSize: 9,
                fontWeight: FontWeight.w700,
                color: ScrDeckTheme.indigo,
              ),
            ),
          ),
          const SizedBox(width: 8),

          // Snippet preview
          Expanded(
            child: Text(
              isPrivacyMuted ? '● [PRIVACY MUTED]' : widget.lastClipboardSnippet,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: ScrDeckTheme.monoStyle(
                fontSize: 11,
                color: isPrivacyMuted ? ScrDeckTheme.rose : ScrDeckTheme.textSecondary,
              ),
            ),
          ),
          const SizedBox(width: 8),

          _buildActionButton(label: 'SEND', icon: Icons.arrow_upward, onTap: widget.onSendClipboard),
          const SizedBox(width: 6),
          _buildActionButton(label: 'PASTE', icon: Icons.arrow_downward, onTap: widget.onPasteFromHost),
          const SizedBox(width: 6),

          // Privacy Mute Toggle
          InkWell(
            onTap: () {
              setState(() => isPrivacyMuted = !isPrivacyMuted);
              HapticFeedback.selectionClick();
            },
            borderRadius: BorderRadius.circular(4),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
              decoration: BoxDecoration(
                color: isPrivacyMuted ? ScrDeckTheme.rose.withValues(alpha: 0.2) : Colors.transparent,
                borderRadius: BorderRadius.circular(4),
                border: Border.all(
                  color: isPrivacyMuted ? ScrDeckTheme.rose : ScrDeckTheme.borderHairline,
                ),
              ),
              child: Icon(
                isPrivacyMuted ? Icons.lock : Icons.lock_open,
                size: 13,
                color: isPrivacyMuted ? ScrDeckTheme.rose : ScrDeckTheme.textMuted,
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildActionButton({
    required String label,
    required IconData icon,
    required VoidCallback onTap,
  }) {
    return InkWell(
      onTap: () {
        HapticFeedback.lightImpact();
        onTap();
      },
      borderRadius: BorderRadius.circular(4),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
        decoration: BoxDecoration(
          color: ScrDeckTheme.bgElevated,
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: ScrDeckTheme.borderHairline),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 11, color: ScrDeckTheme.amber),
            const SizedBox(width: 3),
            Text(
              label,
              style: ScrDeckTheme.monoStyle(
                fontSize: 10,
                fontWeight: FontWeight.w700,
                color: ScrDeckTheme.textPrimary,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildModifierKey(String label, bool isActive, double scale) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: () => _handleKeyTap(label),
        borderRadius: BorderRadius.circular(6),
        child: Container(
          padding: EdgeInsets.symmetric(
            horizontal: (8 * scale).roundToDouble(),
            vertical: (9 * scale).roundToDouble(),
          ),
          decoration: BoxDecoration(
            color: isActive ? ScrDeckTheme.amber.withValues(alpha: 0.2) : ScrDeckTheme.bgCardSub,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(
              color: isActive ? ScrDeckTheme.amber : ScrDeckTheme.borderHairline,
              width: 1.2,
            ),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 5,
                height: 5,
                decoration: BoxDecoration(
                  color: isActive ? ScrDeckTheme.amber : ScrDeckTheme.textDim,
                  shape: BoxShape.circle,
                ),
              ),
              const SizedBox(width: 5),
              Text(
                // Abbreviate on tiny screens
                scale < 0.75 ? _abbreviateModifier(label) : label,
                style: ScrDeckTheme.monoStyle(
                  fontSize: (11 * scale).clamp(9.0, 11.0),
                  fontWeight: FontWeight.w700,
                  color: isActive ? ScrDeckTheme.amber : ScrDeckTheme.textPrimary,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  String _abbreviateModifier(String label) {
    switch (label) {
      case 'CTRL': return 'CTL';
      case 'SHIFT': return 'SHF';
      case 'CMD/WIN': return 'CMD';
      default: return label;
    }
  }

  Widget _buildKeycap(
    String label, {
    required double scale,
    double baseWidth = 44,
    Color? color,
  }) {
    final w = (baseWidth * scale).roundToDouble();
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: () => _handleKeyTap(label),
        borderRadius: BorderRadius.circular(6),
        child: Container(
          width: w,
          height: (38 * scale).clamp(30.0, 38.0),
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: ScrDeckTheme.bgCardSub,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(color: ScrDeckTheme.borderHairline),
          ),
          child: Text(
            label,
            style: ScrDeckTheme.monoStyle(
              fontSize: (11 * scale).clamp(9.0, 11.0),
              fontWeight: FontWeight.w700,
              color: color ?? ScrDeckTheme.textPrimary,
            ),
          ),
        ),
      ),
    );
  }
}
