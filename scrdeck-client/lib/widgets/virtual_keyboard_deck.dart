import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../theme/scrdeck_theme.dart';

/// Full-featured Hardware-Styled Virtual Keyboard Deck
/// Includes Function row (Esc, Tab, F1-F12), latchable Modifier keys (Ctrl, Alt, Shift, Cmd/Win),
/// navigation arrows, and Universal Clipboard quick actions.
class VirtualKeyboardDeck extends StatefulWidget {
  final Function(String keyName) onKeyPress;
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

    if (key == 'CTRL') {
      setState(() => isCtrlActive = !isCtrlActive);
    } else if (key == 'ALT') {
      setState(() => isAltActive = !isAltActive);
    } else if (key == 'SHIFT') {
      setState(() => isShiftActive = !isShiftActive);
    } else if (key == 'CMD/WIN') {
      setState(() => isCmdActive = !isCmdActive);
    }

    widget.onKeyPress(key);
  }

  @override
  Widget build(BuildContext context) {
    return Container(
      decoration: const BoxDecoration(
        color: ScrDeckTheme.bgCard,
        border: Border(top: BorderSide(color: ScrDeckTheme.borderHairline)),
      ),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          // Row 1: Universal Clipboard Bar
          _buildClipboardBar(),
          const SizedBox(height: 8),

          // Row 2: Function Keys (Esc, Tab, F1 - F12)
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Row(
              children: [
                _buildKeycap('ESC', width: 50, color: ScrDeckTheme.amber),
                _buildKeycap('TAB', width: 50),
                const SizedBox(width: 8),
                for (int i = 1; i <= 12; i++) ...[
                  _buildKeycap('F$i', width: 44),
                  if (i % 4 == 0 && i != 12) const SizedBox(width: 6),
                ],
              ],
            ),
          ),
          const SizedBox(height: 6),

          // Row 3: Modifiers & Navigation Keys
          Row(
            children: [
              _buildModifierKey('CTRL', isCtrlActive),
              const SizedBox(width: 4),
              _buildModifierKey('ALT', isAltActive),
              const SizedBox(width: 4),
              _buildModifierKey('SHIFT', isShiftActive),
              const SizedBox(width: 4),
              _buildModifierKey('CMD/WIN', isCmdActive),
              const SizedBox(width: 4),

              // Spacebar
              Expanded(
                child: _buildKeycap('SPACE', isFullWidth: true),
              ),
              const SizedBox(width: 4),

              // Arrow Keys & Actions
              _buildKeycap('←', width: 42),
              const SizedBox(width: 4),
              _buildKeycap('↑', width: 42),
              const SizedBox(width: 4),
              _buildKeycap('↓', width: 42),
              const SizedBox(width: 4),
              _buildKeycap('→', width: 42),
              const SizedBox(width: 4),
              _buildKeycap('BKSP', width: 56, color: ScrDeckTheme.rose),
              const SizedBox(width: 4),
              _buildKeycap('ENTER', width: 64, color: ScrDeckTheme.emerald),
            ],
          ),
        ],
      ),
    );
  }

  Widget _buildClipboardBar() {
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
              'UNIVERSAL CLIPBOARD',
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
              isPrivacyMuted ? '● [PRIVACY MUTED — SYNC PAUSED]' : widget.lastClipboardSnippet,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: ScrDeckTheme.monoStyle(
                fontSize: 11,
                color: isPrivacyMuted ? ScrDeckTheme.rose : ScrDeckTheme.textSecondary,
              ),
            ),
          ),
          const SizedBox(width: 8),

          // Quick Action 1: Send Local Clipboard
          _buildActionButton(
            label: 'SEND',
            icon: Icons.arrow_upward,
            onTap: widget.onSendClipboard,
          ),
          const SizedBox(width: 6),

          // Quick Action 2: Paste from Host
          _buildActionButton(
            label: 'PASTE',
            icon: Icons.arrow_downward,
            onTap: widget.onPasteFromHost,
          ),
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

  Widget _buildModifierKey(String label, bool isActive) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: () => _handleKeyTap(label),
        borderRadius: BorderRadius.circular(6),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 10),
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
                label,
                style: ScrDeckTheme.monoStyle(
                  fontSize: 11,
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

  Widget _buildKeycap(
    String label, {
    double width = 44,
    Color? color,
    bool isFullWidth = false,
  }) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: () => _handleKeyTap(label),
        borderRadius: BorderRadius.circular(6),
        child: Container(
          width: isFullWidth ? null : width,
          height: 38,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: ScrDeckTheme.bgCardSub,
            borderRadius: BorderRadius.circular(6),
            border: Border.all(color: ScrDeckTheme.borderHairline),
          ),
          child: Text(
            label,
            style: ScrDeckTheme.monoStyle(
              fontSize: 11,
              fontWeight: FontWeight.w700,
              color: color ?? ScrDeckTheme.textPrimary,
            ),
          ),
        ),
      ),
    );
  }
}
