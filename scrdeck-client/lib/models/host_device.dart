enum HostConnectionType {
  usbWired,
  wifiLan,
  manual,
}

enum DisplayMode {
  extend,
  mirror,
  inputOnly,
}

class HostDevice {
  final String id;
  final String name;
  final String ip;
  final int port;
  final String osType; // "Linux (Wayland)", "macOS (Apple Silicon)", "Windows 11"
  final HostConnectionType connectionType;
  final double latencyMs;
  final bool isUsbDirect;
  final bool isPaired;

  const HostDevice({
    required this.id,
    required this.name,
    required this.ip,
    required this.port,
    required this.osType,
    this.connectionType = HostConnectionType.wifiLan,
    this.latencyMs = 12.0,
    this.isUsbDirect = false,
    this.isPaired = false,
  });

  String get endpoint => '$ip:$port';

  String get connectionBadgeLabel {
    if (isUsbDirect) {
      return 'USB 3.2 • 0-LAG';
    }
    return 'Wi-Fi 5GHz • ${latencyMs.toStringAsFixed(0)}ms';
  }
}
