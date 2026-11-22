/// Universal Virtual Keycode & ASCII Keyboard lookup table.
///
/// Maps key display labels to standard virtual keycodes (VK) / ASCII codes
/// expected by the host's OS Input Injector (`enigo_backend.rs`):
/// - Control keys: ESC(27), TAB(9), ENTER(13), BKSP(8), SPACE(32), DEL(46)
/// - Navigation: ←(37), ↑(38), →(39), ↓(40)
/// - Modifiers: SHIFT(16), CTRL(17), ALT(18), CMD/WIN(91)
/// - Function keys: F1(112) through F12(123)
/// - Alphanumeric & Punctuation: Standard ASCII byte (e.g. 'A'=65, '1'=49)
class HidKeymap {
  HidKeymap._();

  static const Map<String, int> _table = {
    // ── Control Keys ──────────────────────────────────────────────
    'BKSP': 8,
    'TAB': 9,
    'ENTER': 13,
    'ESC': 27,
    'SPACE': 32,
    'DEL': 46,
    'INS': 45,
    'HOME': 36,
    'END': 35,
    'PGUP': 33,
    'PGDN': 34,
    'CAPSLOCK': 20,

    // ── Modifier Keys (Virtual Keycodes) ──────────────────────────
    'SHIFT': 16,
    'CTRL': 17,
    'ALT': 18,
    'CMD/WIN': 91,

    // ── Arrow Keys ────────────────────────────────────────────────
    '←': 37,
    '↑': 38,
    '→': 39,
    '↓': 40,

    // ── Function Keys (VK_F1 = 112 .. VK_F12 = 123) ───────────────
    'F1': 112,
    'F2': 113,
    'F3': 114,
    'F4': 115,
    'F5': 116,
    'F6': 117,
    'F7': 118,
    'F8': 119,
    'F9': 120,
    'F10': 121,
    'F11': 122,
    'F12': 123,
  };

  /// Returns the virtual keycode or ASCII code for the given key label.
  ///
  /// - Named keys (ESC, TAB, ENTER, BKSP, F1-F12, arrows, modifiers) are looked
  ///   up in [_table].
  /// - Single character keys ('A'-'Z', 'a'-'z', '0'-'9', punctuation) return their
  ///   exact ASCII code unit.
  static int resolve(String keyLabel) {
    if (keyLabel.isEmpty) return 0;

    final entry = _table[keyLabel] ?? _table[keyLabel.toUpperCase()];
    if (entry != null) return entry;

    // Single printable character fallback: return exact ASCII / Unicode code unit
    if (keyLabel.length == 1) {
      return keyLabel.codeUnitAt(0);
    }

    return 0;
  }

  /// Whether the given label is a latchable modifier key.
  static bool isModifier(String keyLabel) {
    return const {'CTRL', 'ALT', 'SHIFT', 'CMD/WIN'}.contains(keyLabel);
  }
}
