import 'package:material_ui/material_ui.dart';

/// ScrDeck Precision Hardware Utility Theme
/// Inspired by Teenage Engineering, Raycast, and tactical telemetry monitors.
/// Dark-first & true-black OLED friendly (0% pixel power on black areas).
class ScrDeckTheme {
  // Pure Black Canvas for OLED power saving
  static const Color bgCanvas = Color(0xFF000000);
  // Dark Carbon Surfaces
  static const Color bgCard = Color(0xFF0A0D14);
  static const Color bgCardSub = Color(0xFF111622);
  static const Color bgElevated = Color(0xFF161C28);

  // Hairline Technical Borders
  static const Color borderHairline = Color(0x14FFFFFF); // rgba(255, 255, 255, 0.08)
  static const Color borderActive = Color(0x33FFFFFF);   // rgba(255, 255, 255, 0.20)
  static const Color borderFocus = Color(0xFFF59E0B);    // Safety Amber

  // Tactical Accent Colors
  static const Color amber = Color(0xFFF59E0B);   // Safety / Telemetry Accent
  static const Color emerald = Color(0xFF10B981); // Active Link / OK
  static const Color cyan = Color(0xFF06B6D4);    // USB / High-Speed
  static const Color rose = Color(0xFFF43F5E);    // Disconnect / Warning
  static const Color indigo = Color(0xFF6366F1);  // Mode Accent

  // Typography Colors
  static const Color textPrimary = Color(0xFFF8FAFC);
  static const Color textSecondary = Color(0xFF94A3B8);
  static const Color textMuted = Color(0xFF64748B);
  static const Color textDim = Color(0xFF475569);

  // Monospace Font Stack
  static const List<String> monoFonts = [
    'ui-monospace',
    'SF Mono',
    'Cascadia Code',
    'JetBrains Mono',
    'Menlo',
    'Consolas',
    'monospace',
  ];

  static TextStyle monoStyle({
    double fontSize = 12,
    FontWeight fontWeight = FontWeight.w600,
    Color color = textPrimary,
    double? letterSpacing = 0.5,
  }) {
    return TextStyle(
      fontFamilyFallback: monoFonts,
      fontSize: fontSize,
      fontWeight: fontWeight,
      color: color,
      letterSpacing: letterSpacing,
    );
  }

  static TextStyle labelStyle({
    double fontSize = 10,
    FontWeight fontWeight = FontWeight.w700,
    Color color = textMuted,
    double letterSpacing = 1.0,
  }) {
    return TextStyle(
      fontFamilyFallback: monoFonts,
      fontSize: fontSize,
      fontWeight: fontWeight,
      color: color,
      letterSpacing: letterSpacing,
    );
  }

  static ThemeData get darkTheme {
    return ThemeData(
      brightness: Brightness.dark,
      scaffoldBackgroundColor: bgCanvas,
      primaryColor: amber,
      colorScheme: const ColorScheme.dark(
        primary: amber,
        secondary: cyan,
        surface: bgCard,
        error: rose,
        onPrimary: Colors.black,
        onSurface: textPrimary,
      ),
      cardTheme: const CardThemeData(
        color: bgCard,
        elevation: 0,
        shape: RoundedRectangleBorder(
          side: BorderSide(color: borderHairline, width: 1),
          borderRadius: BorderRadius.all(Radius.circular(8)),
        ),
      ),
      appBarTheme: const AppBarTheme(
        backgroundColor: bgCard,
        elevation: 0,
        centerTitle: false,
        iconTheme: IconThemeData(color: textPrimary),
      ),
      dividerTheme: const DividerThemeData(
        color: borderHairline,
        thickness: 1,
        space: 1,
      ),
      splashFactory: InkRipple.splashFactory,
    );
  }
}
