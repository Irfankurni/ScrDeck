import 'package:flutter_test/flutter_test.dart';
import 'package:scrdeck_client/main.dart';
import 'package:scrdeck_client/screens/discovery_pairing_screen.dart';

void main() {
  testWidgets('ScrDeckClientApp smoke test', (WidgetTester tester) async {
    await tester.pumpWidget(const ScrDeckClientApp());
    expect(find.byType(DiscoveryPairingScreen), findsOneWidget);
    expect(find.text('DISCOVERED HOSTS ON LAN (mDNS)'), findsOneWidget);
  });
}
