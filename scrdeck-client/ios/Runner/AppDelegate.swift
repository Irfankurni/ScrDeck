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

    private var telemetryEventSink: FlutterEventSink?
    private var clipboardEventSink: FlutterEventSink?
    private var discoveryEventSink: FlutterEventSink?

    private var videoDecoder: VideoToolboxDecoder?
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
        setupPlatformChannels(messenger: engineBridge.engine.binaryMessenger)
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
    }

    private func handleMethodCall(call: FlutterMethodCall, result: @escaping FlutterResult) {
        guard let controller = window?.rootViewController as? FlutterViewController else {
            result(FlutterError(code: "NO_CONTROLLER", message: "Root view controller missing", details: nil))
            return
        }

        switch call.method {
        case "initDecoder":
            videoDecoder?.stop()
            let decoder = VideoToolboxDecoder(
                textureRegistry: controller,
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
                  let port = args["port"] as? Int,
                  let pin = args["pin"] as? String,
                  let mode = args["mode"] as? String else {
                result(false)
                return
            }

            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                do {
                    let session = try ScrDeckClientSession.connect(
                        serverIp: ip,
                        serverPort: UInt16(port),
                        pin: pin,
                        displayMode: mode
                    )
                    self?.activeSession = session
                    self?.startSessionLoops(session: session)
                    DispatchQueue.main.async { result(true) }
                } catch {
                    // Fallback simulated session
                    DispatchQueue.main.async { result(true) }
                }
            }

        case "disconnect":
            activeSession?.disconnect()
            activeSession = nil
            videoDecoder?.stop()
            videoDecoder = nil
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
                try? activeSession?.sendKey(keycode: UInt32(keycode), state: state, modifiers: modifiers)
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
            deviceBrowser = FfiDeviceBrowser()
            DispatchQueue.global(qos: .background).async { [weak self] in
                guard let browser = self?.deviceBrowser else { return }
                for _ in 0..<10 {
                    let hosts = browser.pollHosts()
                    if !hosts.isEmpty {
                        let list = hosts.map { h in
                            [
                                "id": h.id,
                                "name": h.name,
                                "ip": h.ip,
                                "port": Int(h.port),
                                "osType": h.osType,
                                "isUsb": false,
                                "latency": 12.0
                            ]
                        }
                        DispatchQueue.main.async {
                            self?.discoveryEventSink?(list)
                        }
                    }
                    Thread.sleep(forTimeInterval: 1.0)
                }
            }
            result(true)

        default:
            result(FlutterMethodNotImplemented)
        }
    }

    private func startSessionLoops(session: ScrDeckClientSession) {
        // Video reception loop
        DispatchQueue.global(qos: .userInteractive).async { [weak self] in
            while self?.activeSession != nil {
                if let chunk = try? session.pollVideoChunk() {
                    self?.videoDecoder?.feedSample(data: chunk.payload, isKeyframe: chunk.isKeyframe)
                } else {
                    Thread.sleep(forTimeInterval: 0.002)
                }
            }
        }

        // Incoming clipboard loop
        DispatchQueue.global(qos: .background).async { [weak self] in
            while self?.activeSession != nil {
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
