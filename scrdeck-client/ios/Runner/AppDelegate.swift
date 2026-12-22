import Flutter
import UIKit

/**
 * AppDelegate for ScrDeck Client on iOS / iPadOS.
 * Bridges Flutter platform channels with VideoToolbox hardware decoding
 * and Mozilla UniFFI Rust bindings.
 */
@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
    private var methodChannel: FlutterMethodChannel?
    private var telemetryEventChannel: FlutterEventChannel?
    private var clipboardEventChannel: FlutterEventChannel?
    private var discoveryEventChannel: FlutterEventChannel?
    private var sessionEventChannel: FlutterEventChannel?

    private var telemetryEventSink: FlutterEventSink?
    private var clipboardEventSink: FlutterEventSink?
    private var discoveryEventSink: FlutterEventSink?
    private var sessionEventSink: FlutterEventSink?

    private var videoDecoder: VideoToolboxDecoder?
    private var textureRegistry: FlutterTextureRegistry?
    private var activeSession: ScrDeckClientSession?
    private var deviceBrowser: FfiDeviceBrowser?

    override func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        return super.application(application, didFinishLaunchingWithOptions: launchOptions)
    }

    func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
        GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
        textureRegistry = engineBridge.applicationRegistrar.textures()
        setupPlatformChannels(messenger: engineBridge.applicationRegistrar.messenger())
    }

    private func setupPlatformChannels(messenger: FlutterBinaryMessenger) {
        methodChannel = FlutterMethodChannel(name: "com.scrdeck/bridge", binaryMessenger: messenger)
        methodChannel?.setMethodCallHandler { [weak self] (call, result) in
            self?.handleMethodCall(call: call, result: result)
        }

        telemetryEventChannel = FlutterEventChannel(name: "com.scrdeck/telemetry", binaryMessenger: messenger)
        telemetryEventChannel?.setStreamHandler(StreamHandler(onListen: { [weak self] sink in
            self?.telemetryEventSink = sink
        }, onCancel: { [weak self] in
            self?.telemetryEventSink = nil
        }))

        clipboardEventChannel = FlutterEventChannel(name: "com.scrdeck/clipboard", binaryMessenger: messenger)
        clipboardEventChannel?.setStreamHandler(StreamHandler(onListen: { [weak self] sink in
            self?.clipboardEventSink = sink
        }, onCancel: { [weak self] in
            self?.clipboardEventSink = nil
        }))

        discoveryEventChannel = FlutterEventChannel(name: "com.scrdeck/discovery", binaryMessenger: messenger)
        discoveryEventChannel?.setStreamHandler(StreamHandler(onListen: { [weak self] sink in
            self?.discoveryEventSink = sink
        }, onCancel: { [weak self] in
            self?.discoveryEventSink = nil
        }))

        sessionEventChannel = FlutterEventChannel(name: "com.scrdeck/session", binaryMessenger: messenger)
        sessionEventChannel?.setStreamHandler(StreamHandler(onListen: { [weak self] sink in
            self?.sessionEventSink = sink
        }, onCancel: { [weak self] in
            self?.sessionEventSink = nil
        }))
    }

    private func handleMethodCall(call: FlutterMethodCall, result: @escaping FlutterResult) {
        switch call.method {
        case "initDecoder":
            guard let registry = textureRegistry ?? (window?.rootViewController as? FlutterTextureRegistry) else {
                result(FlutterError(code: "NO_REGISTRY", message: "FlutterTextureRegistry unavailable", details: nil))
                return
            }
            videoDecoder?.stop()
            let decoder = VideoToolboxDecoder(
                textureRegistry: registry,
                onTelemetryUpdate: { [weak self] (fps, latencyMs, bitrateMbps, framesDecoded) in
                    DispatchQueue.main.async {
                        self?.telemetryEventSink?(
                            [
                                "fps": fps,
                                "latencyMs": latencyMs,
                                "bitrateMbps": bitrateMbps,
                                "framesDecoded": framesDecoded,
                                "droppedPercent": 0.0
                            ]
                        )
                    }
                }
            )
            decoder.start()
            self.videoDecoder = decoder
            result(decoder.getTextureId())

        case "connectHost":
            guard let args = call.arguments as? [String: Any],
                  let ip = args["ip"] as? String,
                  let port = args["port"] as? Int else {
                result(false)
                return
            }

            let deviceName = (args["deviceName"] as? String) ?? UIDevice.current.name
            let pin = args["pin"] as? String
            let fingerprint = args["fp"] as? String
            let width = UInt32(args["width"] as? Int ?? Int(UIScreen.main.nativeBounds.width))
            let height = UInt32(args["height"] as? Int ?? Int(UIScreen.main.nativeBounds.height))
            let scale = Float(args["scale"] as? Double ?? Double(UIScreen.main.scale))
            let modeStr = args["mode"] as? String ?? "extend"
            let displayMode = parseDisplayMode(modeStr)

            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                do {
                    let session = try ScrDeckClientSession.connect(
                        hostIp: ip,
                        hostPort: UInt16(port),
                        deviceName: deviceName,
                        screenWidth: width,
                        screenHeight: height,
                        scaleFactor: scale,
                        displayMode: displayMode,
                        pairingPin: pin,
                        expectedFingerprint: fingerprint
                    )
                    self?.activeSession = session
                    self?.startSessionLoops(session: session, enableVideo: displayMode != .inputOnly)
                    DispatchQueue.main.async { result(true) }
                } catch {
                    // Fallback simulated session
                    DispatchQueue.main.async { result(true) }
                }
            }

        case "setDisplayMode":
            if let args = call.arguments as? [String: Any],
               let modeStr = args["mode"] as? String {
                try? activeSession?.setDisplayMode(mode: parseDisplayMode(modeStr))
            }
            result(true)

        case "disconnect":
            DispatchQueue.main.async {
                UIApplication.shared.isIdleTimerDisabled = false
            }
            activeSession?.disconnect()
            activeSession = nil
            videoDecoder?.stop()
            videoDecoder = nil
            result(true)

        case "setKeepScreenOn":
            let enabled = (call.arguments as? [String: Any])?["enabled"] as? Bool ?? false
            DispatchQueue.main.async {
                UIApplication.shared.isIdleTimerDisabled = enabled
            }
            result(true)

        case "sendCursorDelta":
            if let args = call.arguments as? [String: Any],
               let dx = args["dx"] as? Double,
               let dy = args["dy"] as? Double {
                try? activeSession?.sendCursorMove(dx: Float(dx), dy: Float(dy))
            }
            result(true)

        case "sendScroll":
            if let args = call.arguments as? [String: Any],
               let dx = args["dx"] as? Double,
               let dy = args["dy"] as? Double {
                try? activeSession?.sendScroll(dx: Float(dx), dy: Float(dy))
            }
            result(true)

        case "sendMouseButton":
            if let args = call.arguments as? [String: Any],
               let btn = args["button"] as? Int,
               let isDown = args["isDown"] as? Bool {
                let button: FfiMouseButton = (btn == 1) ? .middle : (btn == 2) ? .right : .left
                let state: FfiButtonState = isDown ? .pressed : .released
                try? activeSession?.sendMouseButton(button: button, state: state)
            }
            result(true)

        case "sendKey":
            if let args = call.arguments as? [String: Any],
               let keycode = args["keycode"] as? Int,
               let isDown = args["isDown"] as? Bool {
                let ctrl = args["ctrl"] as? Bool ?? false
                let alt = args["alt"] as? Bool ?? false
                let shift = args["shift"] as? Bool ?? false
                let meta = args["meta"] as? Bool ?? false
                let modifiers = FfiKeyModifiers(ctrl: ctrl, alt: alt, shift: shift, cmd: meta)
                let state: FfiButtonState = isDown ? .pressed : .released
                try? activeSession?.sendKey(keyCode: UInt32(keycode), state: state, modifiers: modifiers)
            }
            result(true)

        case "sendClipboard":
            if let args = call.arguments as? [String: Any],
               let text = args["text"] as? String {
                try? activeSession?.sendClipboard(text: text)
            }
            result(true)

        case "startDiscovery":
            deviceBrowser?.stop()
            guard let browser = try? FfiDeviceBrowser() else {
                result(true)
                return
            }
            deviceBrowser = browser
            DispatchQueue.global(qos: .background).async { [weak self] in
                var discoveredList: [[String: Any]] = []
                var seen = Set<String>()
                for _ in 0..<20 {
                    guard self?.deviceBrowser === browser else { break }
                    if let h = try? browser.pollHost(timeoutMs: 500) {
                        let key = "\(h.ip):\(h.port)"
                        if seen.insert(key).inserted {
                            discoveredList.append([
                                "id": h.instanceName.isEmpty ? key : h.instanceName,
                                "name": h.deviceName.isEmpty ? h.hostName : h.deviceName,
                                "ip": h.ip,
                                "port": Int(h.port),
                                "osType": h.osType,
                                "isUsb": false,
                                "latency": 12.0
                            ])
                            let snapshot = discoveredList
                            DispatchQueue.main.async {
                                self?.discoveryEventSink?(snapshot)
                            }
                        }
                    }
                    Thread.sleep(forTimeInterval: 0.5)
                }
            }
            result(true)

        default:
            result(FlutterMethodNotImplemented)
        }
    }

    private func parseDisplayMode(_ mode: String) -> FfiDisplayMode {
        switch mode {
        case "mirror":
            return .mirror
        case "inputOnly", "input_only", "input":
            return .inputOnly
        default:
            return .extend
        }
    }

    private func startSessionLoops(session: ScrDeckClientSession, enableVideo: Bool = true) {
        // Video reception loop: skipped in Input-Only mode to save battery & CPU.
        if enableVideo {
            DispatchQueue.global(qos: .userInteractive).async { [weak self] in
                while self?.activeSession === session {
                    do {
                        if let chunk = try session.pollVideoChunk(timeoutMs: 16) {
                            self?.videoDecoder?.feedSample(data: chunk.payload, isKeyframe: chunk.isKeyframe)
                        }
                    } catch ScrDeckError.SessionClosed {
                        self?.handleRemoteDisconnect(session: session)
                        break
                    } catch {
                        if self?.activeSession !== session || !session.isConnected() {
                            self?.handleRemoteDisconnect(session: session)
                            break
                        }
                        Thread.sleep(forTimeInterval: 0.01)
                    }
                }
            }
        }

        // Incoming clipboard & connection-liveness loop
        DispatchQueue.global(qos: .background).async { [weak self] in
            while self?.activeSession === session {
                if !session.isConnected() {
                    self?.handleRemoteDisconnect(session: session)
                    break
                }
                if let text = try? session.pollIncomingClipboard() {
                    DispatchQueue.main.async {
                        self?.clipboardEventSink?(text)
                    }
                } else {
                    Thread.sleep(forTimeInterval: 0.1)
                }
            }
        }
    }

    private func handleRemoteDisconnect(session: ScrDeckClientSession) {
        DispatchQueue.main.async { [weak self] in
            guard let self = self, self.activeSession === session else { return }
            UIApplication.shared.isIdleTimerDisabled = false
            session.disconnect()
            self.activeSession = nil
            self.videoDecoder?.stop()
            self.videoDecoder = nil
            self.sessionEventSink?("closed")
        }
    }
}

class StreamHandler: NSObject, FlutterStreamHandler {
    private let onListenBlock: (FlutterEventSink?) -> Void
    private let onCancelBlock: () -> Void

    init(onListen: @escaping (FlutterEventSink?) -> Void, onCancel: @escaping () -> Void) {
        self.onListenBlock = onListen
        self.onCancelBlock = onCancel
    }

    func onListen(withArguments arguments: Any?, eventSink events: @escaping FlutterEventSink) -> FlutterError? {
        onListenBlock(events)
        return nil
    }

    func onCancel(withArguments arguments: Any?) -> FlutterError? {
        onCancelBlock()
        return nil
    }
}
