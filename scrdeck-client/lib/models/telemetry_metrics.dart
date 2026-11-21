enum StreamInputMode {
  touch,
  stylus,
}

class ClientTelemetry {
  final double fps;
  final double latencyMs;
  final double bitrateMbps;
  final int framesDecoded;
  final double droppedFramesPercent;
  final StreamInputMode inputMode;
  final bool isOrientationLocked;
  final int rotationDegrees;

  const ClientTelemetry({
    this.fps = 60.0,
    this.latencyMs = 12.4,
    this.bitrateMbps = 15.0,
    this.framesDecoded = 1240,
    this.droppedFramesPercent = 0.0,
    this.inputMode = StreamInputMode.touch,
    this.isOrientationLocked = false,
    this.rotationDegrees = 0,
  });

  ClientTelemetry copyWith({
    double? fps,
    double? latencyMs,
    double? bitrateMbps,
    int? framesDecoded,
    double? droppedFramesPercent,
    StreamInputMode? inputMode,
    bool? isOrientationLocked,
    int? rotationDegrees,
  }) {
    return ClientTelemetry(
      fps: fps ?? this.fps,
      latencyMs: latencyMs ?? this.latencyMs,
      bitrateMbps: bitrateMbps ?? this.bitrateMbps,
      framesDecoded: framesDecoded ?? this.framesDecoded,
      droppedFramesPercent: droppedFramesPercent ?? this.droppedFramesPercent,
      inputMode: inputMode ?? this.inputMode,
      isOrientationLocked: isOrientationLocked ?? this.isOrientationLocked,
      rotationDegrees: rotationDegrees ?? this.rotationDegrees,
    );
  }
}
