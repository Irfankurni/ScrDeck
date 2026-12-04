import 'dart:async';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import '../models/host_device.dart';
import '../services/native_bridge.dart';
import '../theme/scrdeck_theme.dart';
import '../widgets/qr_scanner_modal.dart';
import 'display_hud_screen.dart';
import 'input_only_deck_screen.dart';

/// Precision dual-display hardware mark matching the ScrDeck app icon.
class _ScrDeckBrandMark extends StatelessWidget {
  final double size;
  const _ScrDeckBrandMark({this.size = 22});

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: Size.square(size),
      painter: _ScrDeckBrandPainter(),
    );
  }
}

class _ScrDeckBrandPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width / 24.0;
    final amberStroke = Paint()
      ..color = ScrDeckTheme.amber
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.0 * s;
    final cyanFill = Paint()
      ..color = ScrDeckTheme.bgElevated
      ..style = PaintingStyle.fill;
    final cyanStroke = Paint()
      ..color = ScrDeckTheme.cyan
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2.0 * s;

    // Host display (amber)
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(2.5 * s, 4.0 * s, 12.5 * s, 9.0 * s),
        Radius.circular(2.0 * s),
      ),
      amberStroke,
    );

    // Mobile deck display (cyan)
    final deckRect = RRect.fromRectAndRadius(
      Rect.fromLTWH(9.5 * s, 9.5 * s, 11.5 * s, 10.5 * s),
      Radius.circular(2.2 * s),
    );
    canvas.drawRRect(deckRect, cyanFill);
    canvas.drawRRect(deckRect, cyanStroke);
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => false;
}

/// Screen 1: Discovery & Pairing Screen
/// - Auto-discovered mDNS Host List (PC / Mac / Linux)
/// - Direct USB Wired Connection indicator
/// - QR Code Scanner & Manual IP/PIN connection
/// - Mode Selector: Extend Display, Mirror Display, Input-Only Mode
class DiscoveryPairingScreen extends StatefulWidget {
  const DiscoveryPairingScreen({super.key});

  @override
  State<DiscoveryPairingScreen> createState() => _DiscoveryPairingScreenState();
}

class _DiscoveryPairingScreenState extends State<DiscoveryPairingScreen> {
  DisplayMode selectedMode = DisplayMode.extend;
  bool isUsbConnected = false; // Real USB detection (defaults to false until connection detected)
  bool isScanning = false;
  StreamSubscription? _discoverySub;
  Timer? _usbCheckTimer;

  // Discovered hosts (mDNS on LAN & USB)
  final List<HostDevice> discoveredHosts = [];

  @override
  void initState() {
    super.initState();
    _startMdnsDiscovery();
    _checkUsb();
    _usbCheckTimer = Timer.periodic(const Duration(seconds: 2), (_) => _checkUsb());
  }

  @override
  void dispose() {
    _usbCheckTimer?.cancel();
    _discoverySub?.cancel();
    super.dispose();
  }

  Future<void> _checkUsb() async {
    final connected = await NativeBridge.instance.checkUsbConnected();
    if (mounted && isUsbConnected != connected) {
      setState(() => isUsbConnected = connected);
    }
  }

  void _startMdnsDiscovery() {
    setState(() => isScanning = true);
    NativeBridge.instance.startDiscovery();
    _discoverySub?.cancel();
    _discoverySub = NativeBridge.instance.discoveredHostsStream.listen((newHosts) {
      if (!mounted) return;
      setState(() {
        isScanning = false;
        for (final nh in newHosts) {
          final idx = discoveredHosts.indexWhere((h) => h.ip == nh.ip && h.port == nh.port);
          if (idx >= 0) {
            discoveredHosts[idx] = nh;
          } else {
            discoveredHosts.add(nh);
          }
        }
      });
    });
  }

  Future<void> _connectToHost(
    HostDevice host, {
    String pin = '849201',
    String? fingerprint,
  }) async {
    HapticFeedback.heavyImpact();

    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        duration: const Duration(milliseconds: 1500),
        backgroundColor: ScrDeckTheme.bgCard,
        content: Text(
          'CONNECTING TO ${host.name} (${host.ip}:${host.port})...',
          style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.amber),
        ),
      ),
    );

    // Connect via UniFFI Native Bridge
    final bool success = await NativeBridge.instance.connectHost(
      ip: host.ip,
      port: host.port,
      pin: pin,
      mode: selectedMode,
      fingerprint: fingerprint,
    );

    if (!mounted) return;

    if (!success) {
      ScaffoldMessenger.of(context).hideCurrentSnackBar();
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          duration: const Duration(seconds: 4),
          backgroundColor: ScrDeckTheme.bgCard,
          content: Text(
            'CONNECTION FAILED: Could not reach ${host.name} (${host.ip}:${host.port}).\nVerify ScrDeck Host is running on PC and same Wi-Fi.',
            style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.rose),
          ),
        ),
      );
      return;
    }

    if (selectedMode == DisplayMode.inputOnly) {
      Navigator.push(
        context,
        MaterialPageRoute(
          builder: (context) => InputOnlyDeckScreen(host: host),
        ),
      );
    } else {
        // Note: initDecoder is now owned by DisplayHudScreen.initState()
      // to avoid a texture-ID race before the first build.
      Navigator.push(
        context,
        MaterialPageRoute(
          builder: (context) => DisplayHudScreen(
            host: host,
            initialMode: selectedMode,
          ),
        ),
      );
    }
  }

  Future<void> _openQrScanner() async {
    HapticFeedback.lightImpact();
    final QrPairingResult? result = await Navigator.push<QrPairingResult>(
      context,
      MaterialPageRoute(
        builder: (context) => const QrScannerModal(),
        fullscreenDialog: true,
      ),
    );
    if (!mounted || result == null) return;
    await _connectToHost(
      result.host,
      pin: result.pin,
      fingerprint: result.fingerprint,
    );
  }

  void _showManualConnectDialog({HostDevice? prefillHost}) {
    final defaultIp = prefillHost != null
        ? "${prefillHost.ip}:${prefillHost.port}"
        : (discoveredHosts.isNotEmpty
            ? "${discoveredHosts.first.ip}:${discoveredHosts.first.port}"
            : (isUsbConnected ? "127.0.0.1:7879" : "192.168.1.100:7878"));
    final ipController = TextEditingController(text: defaultIp);
    final pinController = TextEditingController();

    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: ScrDeckTheme.bgCard,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(10),
          side: const BorderSide(color: ScrDeckTheme.borderActive),
        ),
        title: Text(
          'MANUAL IP & PIN PAIRING',
          style: ScrDeckTheme.monoStyle(
            fontSize: 13,
            fontWeight: FontWeight.w700,
            color: ScrDeckTheme.amber,
          ),
        ),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('HOST ADDRESS (IP:PORT)', style: ScrDeckTheme.labelStyle()),
            const SizedBox(height: 4),
            TextField(
              controller: ipController,
              style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.cyan),
              decoration: InputDecoration(
                filled: true,
                fillColor: ScrDeckTheme.bgCardSub,
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(6),
                  borderSide: const BorderSide(color: ScrDeckTheme.borderHairline),
                ),
              ),
            ),
            const SizedBox(height: 12),
            Text('6-DIGIT VERIFICATION PIN', style: ScrDeckTheme.labelStyle()),
            const SizedBox(height: 4),
            TextField(
              controller: pinController,
              keyboardType: TextInputType.number,
              style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.amber, fontSize: 18),
              decoration: InputDecoration(
                filled: true,
                fillColor: ScrDeckTheme.bgCardSub,
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(6),
                  borderSide: const BorderSide(color: ScrDeckTheme.borderHairline),
                ),
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(ctx),
            child: Text('CANCEL', style: ScrDeckTheme.monoStyle(color: ScrDeckTheme.textMuted)),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(
              backgroundColor: ScrDeckTheme.amber,
              foregroundColor: Colors.black,
            ),
            onPressed: () {
              final pin = pinController.text.trim();
              if (pin.isEmpty) return;
              Navigator.pop(ctx);
              final targetHost = prefillHost ??
                  HostDevice(
                    id: 'manual-1',
                    name: 'Manual Host (${ipController.text})',
                    ip: ipController.text.split(':').first,
                    port: int.tryParse(ipController.text.split(':').last) ?? 7878,
                    osType: 'ScrDeck Remote Host',
                    connectionType: HostConnectionType.manual,
                    latencyMs: 10.0,
                  );
              _connectToHost(targetHost, pin: pin);
            },
            child: Text('CONNECT', style: ScrDeckTheme.monoStyle(color: Colors.black, fontWeight: FontWeight.w700)),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: ScrDeckTheme.bgCanvas,
      appBar: AppBar(
        title: Row(
          children: [
            const _ScrDeckBrandMark(size: 22),
            const SizedBox(width: 8),
            Text(
              'SCRDECK',
              style: ScrDeckTheme.monoStyle(
                fontSize: 15,
                fontWeight: FontWeight.w800,
                letterSpacing: 2,
              ),
            ),
            const SizedBox(width: 6),
            // Only show version badge on wide-enough screens (tablets)
            Builder(builder: (ctx) {
              final w = MediaQuery.of(ctx).size.width;
              if (w < 360) return const SizedBox.shrink();
              return Container(
                padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                decoration: BoxDecoration(
                  color: ScrDeckTheme.bgElevated,
                  borderRadius: BorderRadius.circular(4),
                  border: Border.all(color: ScrDeckTheme.borderHairline),
                ),
                child: Text(
                  w >= 400 ? 'TABLET CLIENT v0.1' : 'v0.1',
                  style: ScrDeckTheme.monoStyle(fontSize: 9, color: ScrDeckTheme.textMuted),
                ),
              );
            }),
          ],
        ),
        actions: [
          // QR Code Scanner Action
          IconButton(
            icon: const Icon(Icons.qr_code_scanner, color: ScrDeckTheme.amber),
            tooltip: 'Scan QR Code from PC',
            onPressed: _openQrScanner,
          ),
          // Manual IP Connect Action
          IconButton(
            icon: const Icon(Icons.settings_ethernet, color: ScrDeckTheme.cyan),
            tooltip: 'Connect via IP:Port & PIN',
            onPressed: _showManualConnectDialog,
          ),
        ],
      ),
      body: SafeArea(
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // 1. Direct USB Cable Banner
              _buildUsbStatusBanner(),
              const SizedBox(height: 14),

              // 2. Mode Selector Pill Group
              _buildModeSelector(),
              const SizedBox(height: 16),

              // 3. Section Header for Discovered Hosts
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Text('DISCOVERED HOSTS ON LAN (mDNS)', style: ScrDeckTheme.labelStyle()),
                  TextButton.icon(
                    onPressed: () {
                      _startMdnsDiscovery();
                    },
                    icon: isScanning
                        ? const SizedBox(
                            width: 12,
                            height: 12,
                            child: CircularProgressIndicator(strokeWidth: 2, color: ScrDeckTheme.amber),
                          )
                        : const Icon(Icons.refresh, size: 14, color: ScrDeckTheme.textSecondary),
                    label: Text(
                      isScanning ? 'SCANNING...' : 'SCAN',
                      style: ScrDeckTheme.monoStyle(fontSize: 10, color: ScrDeckTheme.textSecondary),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 8),

              // 4. Discovered Hosts List (or empty state)
              Expanded(
                child: discoveredHosts.isEmpty
                    ? _buildEmptyDiscoveryState()
                    : ListView.separated(
                        itemCount: discoveredHosts.length,
                        separatorBuilder: (context, index) => const SizedBox(height: 8),
                        itemBuilder: (context, index) {
                          final host = discoveredHosts[index];
                          return _buildHostCard(host);
                        },
                      ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildUsbStatusBanner() {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
      decoration: BoxDecoration(
        color: isUsbConnected ? ScrDeckTheme.cyan.withValues(alpha: 0.08) : ScrDeckTheme.bgCard,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(
          color: isUsbConnected ? ScrDeckTheme.cyan.withValues(alpha: 0.3) : ScrDeckTheme.borderHairline,
        ),
      ),
      child: Row(
        children: [
          Icon(
            isUsbConnected ? Icons.usb : Icons.usb_off,
            color: isUsbConnected ? ScrDeckTheme.cyan : ScrDeckTheme.textDim,
            size: 20,
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Text(
                      isUsbConnected ? 'USB 3.2 CABLE DETECTED' : 'NO USB CONNECTION',
                      style: ScrDeckTheme.monoStyle(
                        fontSize: 11,
                        fontWeight: FontWeight.w700,
                        color: isUsbConnected ? ScrDeckTheme.cyan : ScrDeckTheme.textMuted,
                      ),
                    ),
                    const SizedBox(width: 8),
                    if (isUsbConnected)
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                        decoration: BoxDecoration(
                          color: ScrDeckTheme.cyan.withValues(alpha: 0.2),
                          borderRadius: BorderRadius.circular(3),
                        ),
                        child: Text(
                          '0-LAG WIRED',
                          style: ScrDeckTheme.monoStyle(fontSize: 8, color: ScrDeckTheme.cyan, fontWeight: FontWeight.w800),
                        ),
                      ),
                  ],
                ),
                Text(
                  isUsbConnected
                      ? 'USB tunnel ready • Glass-to-glass latency < 15ms'
                      : 'Plug USB cable (USB Debugging or USB Tethering) for 0-lag',
                  style: TextStyle(
                    fontSize: 11,
                    color: isUsbConnected ? ScrDeckTheme.textSecondary : ScrDeckTheme.textDim,
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildEmptyDiscoveryState() {
    return Center(
      child: Container(
        padding: const EdgeInsets.all(24),
        margin: const EdgeInsets.symmetric(horizontal: 16),
        decoration: BoxDecoration(
          color: ScrDeckTheme.bgCard,
          borderRadius: BorderRadius.circular(10),
          border: Border.all(color: ScrDeckTheme.borderHairline),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Container(
              width: 44,
              height: 44,
              decoration: BoxDecoration(
                color: ScrDeckTheme.bgElevated,
                shape: BoxShape.circle,
                border: Border.all(color: ScrDeckTheme.borderActive),
              ),
              child: Center(
                child: isScanning
                    ? const SizedBox(
                        width: 20,
                        height: 20,
                        child: CircularProgressIndicator(strokeWidth: 2, color: ScrDeckTheme.amber),
                      )
                    : const Icon(Icons.wifi_tethering, color: ScrDeckTheme.amber, size: 22),
              ),
            ),
            const SizedBox(height: 16),
            Text(
              isScanning ? 'SEARCHING FOR HOSTS ON LAN...' : 'NO SCRDECK HOSTS FOUND',
              style: ScrDeckTheme.monoStyle(
                fontSize: 12,
                fontWeight: FontWeight.w700,
                color: ScrDeckTheme.textPrimary,
              ),
            ),
            const SizedBox(height: 6),
            const Text(
              'Make sure ScrDeck Host is running on your PC / Mac connected to the same Wi-Fi subnet.',
              textAlign: TextAlign.center,
              style: TextStyle(fontSize: 11, color: ScrDeckTheme.textSecondary, height: 1.4),
            ),
            const SizedBox(height: 18),
            Row(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                OutlinedButton.icon(
                  onPressed: _startMdnsDiscovery,
                  icon: const Icon(Icons.refresh, size: 14),
                  label: Text('RESCAN', style: ScrDeckTheme.monoStyle(fontSize: 11)),
                ),
                const SizedBox(width: 12),
                ElevatedButton.icon(
                  style: ElevatedButton.styleFrom(
                    backgroundColor: ScrDeckTheme.amber,
                    foregroundColor: Colors.black,
                  ),
                  onPressed: _showManualConnectDialog,
                  icon: const Icon(Icons.settings_ethernet, size: 14),
                  label: Text(
                    'MANUAL IP',
                    style: ScrDeckTheme.monoStyle(fontSize: 11, fontWeight: FontWeight.w700),
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildModeSelector() {
    return LayoutBuilder(
      builder: (context, constraints) {
        final isNarrow = constraints.maxWidth < 340;
        return Container(
          padding: const EdgeInsets.all(4),
          decoration: BoxDecoration(
            color: ScrDeckTheme.bgCard,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: ScrDeckTheme.borderHairline),
          ),
          child: Row(
            children: [
              _buildModePill(
                mode: DisplayMode.extend,
                label: isNarrow ? 'EXTEND' : 'EXTEND DISPLAY',
                code: 'EXT',
                color: ScrDeckTheme.amber,
              ),
              _buildModePill(
                mode: DisplayMode.mirror,
                label: 'MIRROR',
                code: 'MIR',
                color: ScrDeckTheme.cyan,
              ),
              _buildModePill(
                mode: DisplayMode.inputOnly,
                label: isNarrow ? 'INPUT' : 'INPUT-ONLY',
                code: 'HID',
                color: ScrDeckTheme.emerald,
              ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildModePill({
    required DisplayMode mode,
    required String label,
    required String code,
    required Color color,
  }) {
    final isSelected = selectedMode == mode;
    return Expanded(
      child: Material(
        color: Colors.transparent,
        child: InkWell(
          onTap: () {
            HapticFeedback.selectionClick();
            setState(() => selectedMode = mode);
          },
          borderRadius: BorderRadius.circular(6),
          child: Container(
            padding: const EdgeInsets.symmetric(vertical: 8),
            decoration: BoxDecoration(
              color: isSelected ? ScrDeckTheme.bgElevated : Colors.transparent,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(
                color: isSelected ? color.withValues(alpha: 0.5) : Colors.transparent,
                width: 1,
              ),
            ),
            child: Column(
              children: [
                Text(
                  code,
                  style: ScrDeckTheme.monoStyle(
                    fontSize: 10,
                    fontWeight: FontWeight.w800,
                    color: isSelected ? color : ScrDeckTheme.textMuted,
                  ),
                ),
                const SizedBox(height: 2),
                Text(
                  label,
                  textAlign: TextAlign.center,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: ScrDeckTheme.monoStyle(
                    fontSize: 9,
                    fontWeight: FontWeight.w700,
                    color: isSelected ? Colors.white : ScrDeckTheme.textMuted,
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _buildHostCard(HostDevice host) {
    return Material(
      color: Colors.transparent,
      child: InkWell(
        onTap: () => _showManualConnectDialog(prefillHost: host),
        borderRadius: BorderRadius.circular(8),
        child: Container(
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(
            color: ScrDeckTheme.bgCard,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: ScrDeckTheme.borderHairline),
          ),
          child: Row(
            children: [
              // Computer Icon Box
              Container(
                width: 42,
                height: 42,
                decoration: BoxDecoration(
                  color: ScrDeckTheme.bgCardSub,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: ScrDeckTheme.borderHairline),
                ),
                child: const Icon(
                  Icons.laptop_mac,
                  color: ScrDeckTheme.amber,
                  size: 22,
                ),
              ),
              const SizedBox(width: 12),

              // Host Details
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      host.name,
                      style: const TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w700,
                        color: ScrDeckTheme.textPrimary,
                      ),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      '${host.osType} • ${host.endpoint}',
                      style: ScrDeckTheme.monoStyle(
                        fontSize: 10,
                        color: ScrDeckTheme.textMuted,
                      ),
                    ),
                  ],
                ),
              ),

              // Connection Badge & Connect Arrow
              Column(
                crossAxisAlignment: CrossAxisAlignment.end,
                children: [
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                    decoration: BoxDecoration(
                      color: host.isUsbDirect
                          ? ScrDeckTheme.cyan.withValues(alpha: 0.12)
                          : ScrDeckTheme.emerald.withValues(alpha: 0.12),
                      borderRadius: BorderRadius.circular(4),
                      border: Border.all(
                        color: host.isUsbDirect
                            ? ScrDeckTheme.cyan.withValues(alpha: 0.3)
                            : ScrDeckTheme.emerald.withValues(alpha: 0.3),
                      ),
                    ),
                    child: Text(
                      host.connectionBadgeLabel,
                      style: ScrDeckTheme.monoStyle(
                        fontSize: 9,
                        fontWeight: FontWeight.w700,
                        color: host.isUsbDirect ? ScrDeckTheme.cyan : ScrDeckTheme.emerald,
                      ),
                    ),
                  ),
                  const SizedBox(height: 4),
                  Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        'CONNECT',
                        style: ScrDeckTheme.monoStyle(
                          fontSize: 9,
                          fontWeight: FontWeight.w800,
                          color: ScrDeckTheme.amber,
                        ),
                      ),
                      const SizedBox(width: 2),
                      const Icon(Icons.arrow_forward_ios, size: 8, color: ScrDeckTheme.amber),
                    ],
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}
