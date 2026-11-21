import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'screens/discovery_pairing_screen.dart';
import 'theme/scrdeck_theme.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();

  // Hardware dark system overlay
  SystemChrome.setSystemUIOverlayStyle(
    const SystemUiOverlayStyle(
      statusBarColor: Colors.transparent,
      statusBarIconBrightness: Brightness.light,
      systemNavigationBarColor: ScrDeckTheme.bgCanvas,
      systemNavigationBarIconBrightness: Brightness.light,
    ),
  );

  runApp(const ScrDeckClientApp());
}

class ScrDeckClientApp extends StatelessWidget {
  const ScrDeckClientApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'ScrDeck Client',
      debugShowCheckedModeBanner: false,
      theme: ScrDeckTheme.darkTheme,
      home: const DiscoveryPairingScreen(),
    );
  }
}
