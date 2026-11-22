package com.scrdeck.scrdeck_client

import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.NonNull
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import uniffi.scrdeck_core.*

/**
 * Main Android Activity for ScrDeck Client.
 * Bridges Flutter UI with Mozilla UniFFI bindings (`uniffi.scrdeck_core.*`)
 * and low-latency MediaCodec hardware video decoding.
 */
class MainActivity : FlutterActivity(), MethodChannel.MethodCallHandler {
    companion object {
        private const val TAG = "ScrDeckMainActivity"
        private const val BRIDGE_CHANNEL = "com.scrdeck/bridge"
        private const val TELEMETRY_CHANNEL = "com.scrdeck/telemetry"
        private const val CLIPBOARD_CHANNEL = "com.scrdeck/clipboard"
        private const val DISCOVERY_CHANNEL = "com.scrdeck/discovery"
    }

    private var methodChannel: MethodChannel? = null
    private var telemetryEventSink: EventChannel.EventSink? = null
    private var clipboardEventSink: EventChannel.EventSink? = null
    private var discoveryEventSink: EventChannel.EventSink? = null

    private var videoDecoder: MediaCodecVideoDecoder? = null
    private var activeSession: ScrDeckClientSession? = null
    private var deviceBrowser: FfiDeviceBrowser? = null
    private var multicastLock: android.net.wifi.WifiManager.MulticastLock? = null
    private val mainHandler = Handler(Looper.getMainLooper())

    override fun configureFlutterEngine(@NonNull flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)

        methodChannel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, BRIDGE_CHANNEL).apply {
            setMethodCallHandler(this@MainActivity)
        }

        EventChannel(flutterEngine.dartExecutor.binaryMessenger, TELEMETRY_CHANNEL).setStreamHandler(
            object : EventChannel.StreamHandler {
                override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                    telemetryEventSink = events
                }
                override fun onCancel(arguments: Any?) {
                    telemetryEventSink = null
                }
            }
        )

        EventChannel(flutterEngine.dartExecutor.binaryMessenger, CLIPBOARD_CHANNEL).setStreamHandler(
            object : EventChannel.StreamHandler {
                override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                    clipboardEventSink = events
                }
                override fun onCancel(arguments: Any?) {
                    clipboardEventSink = null
                }
            }
        )

        EventChannel(flutterEngine.dartExecutor.binaryMessenger, DISCOVERY_CHANNEL).setStreamHandler(
            object : EventChannel.StreamHandler {
                override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                    discoveryEventSink = events
                }
                override fun onCancel(arguments: Any?) {
                    discoveryEventSink = null
                }
            }
        )
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "initDecoder" -> {
                val width = call.argument<Int>("width") ?: 1920
                val height = call.argument<Int>("height") ?: 1080
                try {
                    val surfaceEntry = flutterEngine?.renderer?.createSurfaceTexture()
                    if (surfaceEntry != null) {
                        videoDecoder?.stop()
                        videoDecoder = MediaCodecVideoDecoder(
                            surfaceEntry = surfaceEntry,
                            width = width,
                            height = height,
                            onTelemetryUpdate = { fps, latencyMs, bitrateMbps, framesDecoded ->
                                mainHandler.post {
                                    telemetryEventSink?.success(
                                        mapOf(
                                            "fps" to fps,
                                            "latencyMs" to latencyMs,
                                            "bitrateMbps" to bitrateMbps,
                                            "framesDecoded" to framesDecoded,
                                            "droppedPercent" to 0.0
                                        )
                                    )
                                }
                            }
                        ).apply {
                            start()
                        }
                        result.success(surfaceEntry.id())
                    } else {
                        result.error("SURFACE_ERROR", "Failed to create SurfaceTexture", null)
                    }
                } catch (e: Exception) {
                    Log.e(TAG, "Error initializing decoder", e)
                    result.error("DECODER_INIT_ERROR", e.message, null)
                }
            }

            "connectHost" -> {
                val ip = call.argument<String>("ip") ?: "127.0.0.1"
                val port = call.argument<Int>("port") ?: 8443
                val width = (call.argument<Int>("width") ?: resources.displayMetrics.widthPixels).toUInt()
                val height = (call.argument<Int>("height") ?: resources.displayMetrics.heightPixels).toUInt()
                val scale = (call.argument<Double>("scale")?.toFloat() ?: resources.displayMetrics.density)
                val deviceName = call.argument<String>("deviceName") ?: "${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}"

                Thread {
                    try {
                        // UniFFI Connect Session
                        val session = ScrDeckClientSession.connect(
                            hostIp = ip,
                            hostPort = port.toUShort(),
                            deviceName = deviceName,
                            screenWidth = width,
                            screenHeight = height,
                            scaleFactor = scale
                        )
                        activeSession = session

                        // Start receiving video chunks and incoming clipboard
                        startSessionLoops(session)
                        mainHandler.post { result.success(true) }
                    } catch (e: Exception) {
                        Log.e(TAG, "UniFFI connect failed to $ip:$port: ${e.message}", e)
                        activeSession = null
                        mainHandler.post { result.error("CONNECT_FAILED", e.message ?: "Connection failed", null) }
                    }
                }.start()
            }

            "disconnect" -> {
                try {
                    activeSession?.disconnect()
                    activeSession = null
                    videoDecoder?.stop()
                    videoDecoder = null
                    result.success(true)
                } catch (e: Exception) {
                    result.success(true)
                }
            }

            "sendCursorDelta" -> {
                val dx = (call.argument<Double>("dx") ?: 0.0).toFloat()
                val dy = (call.argument<Double>("dy") ?: 0.0).toFloat()
                activeSession?.sendCursorMove(dx, dy)
                result.success(true)
            }

            "sendScroll" -> {
                val dx = (call.argument<Double>("dx") ?: 0.0).toFloat()
                val dy = (call.argument<Double>("dy") ?: 0.0).toFloat()
                activeSession?.sendScroll(dx, dy)
                result.success(true)
            }

            "sendMouseButton" -> {
                val buttonIdx = call.argument<Int>("button") ?: 0
                val isDown = call.argument<Boolean>("isDown") ?: false

                val button = when (buttonIdx) {
                    1 -> FfiMouseButton.MIDDLE
                    2 -> FfiMouseButton.RIGHT
                    else -> FfiMouseButton.LEFT
                }
                val state = if (isDown) FfiButtonState.PRESSED else FfiButtonState.RELEASED
                activeSession?.sendMouseButton(button, state)
                result.success(true)
            }

            "sendKey" -> {
                val keycode = call.argument<Int>("keycode") ?: 0
                val isDown = call.argument<Boolean>("isDown") ?: false
                val ctrl = call.argument<Boolean>("ctrl") ?: false
                val alt = call.argument<Boolean>("alt") ?: false
                val shift = call.argument<Boolean>("shift") ?: false
                val meta = call.argument<Boolean>("meta") ?: false

                val modifiers = FfiKeyModifiers(ctrl = ctrl, alt = alt, shift = shift, cmd = meta)
                val state = if (isDown) FfiButtonState.PRESSED else FfiButtonState.RELEASED
                activeSession?.sendKey(keycode.toUInt(), state, modifiers)
                result.success(true)
            }

            "sendClipboard" -> {
                val text = call.argument<String>("text") ?: ""
                activeSession?.sendClipboard(text)
                result.success(true)
            }

            "checkUsbConnected" -> {
                try {
                    val intent = registerReceiver(null, android.content.IntentFilter(android.content.Intent.ACTION_BATTERY_CHANGED))
                    val plugged = intent?.getIntExtra(android.os.BatteryManager.EXTRA_PLUGGED, -1) ?: -1
                    val hasUsbArp = checkArpForUsbHosts().isNotEmpty()
                    val isUsb = plugged == android.os.BatteryManager.BATTERY_PLUGGED_USB || hasUsbArp
                    result.success(isUsb)
                } catch (e: Exception) {
                    result.success(false)
                }
            }

            "startDiscovery" -> {
                try {
                    // Acquire MulticastLock to enable mDNS packet reception on Android Wi-Fi
                    try {
                        val wifiManager = applicationContext.getSystemService(android.content.Context.WIFI_SERVICE) as? android.net.wifi.WifiManager
                        multicastLock?.release()
                        multicastLock = wifiManager?.createMulticastLock("ScrDeckMdnsLock")?.apply {
                            setReferenceCounted(false)
                            acquire()
                        }
                    } catch (e: Exception) {
                        Log.w(TAG, "Failed acquiring MulticastLock: ${e.message}")
                    }

                    deviceBrowser?.stop()
                    val browser = FfiDeviceBrowser()
                    deviceBrowser = browser
                    Thread {
                        val discoveredList = mutableListOf<Map<String, Any>>()
                        val seen = mutableSetOf<String>()
                        while (deviceBrowser === browser) {
                            try {
                                // 1. Check for directly connected USB host peers (RNDIS / USB tethering)
                                val usbHosts = checkArpForUsbHosts()
                                for (usbIp in usbHosts) {
                                    val key = "$usbIp:7878"
                                    if (seen.add(key)) {
                                        discoveredList.add(
                                            mapOf(
                                                "id" to "usb-$usbIp",
                                                "name" to "Host PC (USB Direct)",
                                                "ip" to usbIp,
                                                "port" to 7878,
                                                "osType" to "windows",
                                                "isUsb" to true,
                                                "latency" to 2.0
                                            )
                                        )
                                        val snapshot = ArrayList(discoveredList)
                                        mainHandler.post { discoveryEventSink?.success(snapshot) }
                                    }
                                }

                                // 2. Poll mDNS host discovery on LAN
                                val h = browser.pollHost(500u)
                                if (h != null) {
                                    val key = "${h.ip}:${h.port}"
                                    if (seen.add(key)) {
                                        discoveredList.add(
                                            mapOf(
                                                "id" to if (h.instanceName.isNotEmpty()) h.instanceName else key,
                                                "name" to if (h.deviceName.isNotEmpty()) h.deviceName else h.hostName,
                                                "ip" to h.ip,
                                                "port" to h.port.toInt(),
                                                "osType" to h.osType,
                                                "isUsb" to false,
                                                "latency" to 12.0
                                            )
                                        )
                                        val snapshot = ArrayList(discoveredList)
                                        mainHandler.post { discoveryEventSink?.success(snapshot) }
                                    }
                                }
                            } catch (e: Exception) {
                                Log.w(TAG, "Discovery pollHost error: ${e.message}")
                            }
                            Thread.sleep(250)
                        }
                    }.start()
                    result.success(true)
                } catch (e: Exception) {
                    Log.w(TAG, "Discovery startup exception: ${e.message}")
                    result.success(true)
                }
            }

            else -> result.notImplemented()
        }
    }

    private fun checkArpForUsbHosts(): List<String> {
        val usbIps = mutableListOf<String>()
        try {
            // Use NetworkInterface instead of /proc/net/arp to avoid SELinux avc: denied on Android 10+
            val interfaces = java.net.NetworkInterface.getNetworkInterfaces() ?: return usbIps
            for (iface in interfaces) {
                val name = iface.name.lowercase()
                if (name.startsWith("rndis") || name.startsWith("usb") || name.startsWith("ncm")) {
                    for (addr in iface.inetAddresses) {
                        if (addr is java.net.Inet4Address && !addr.isLoopbackAddress) {
                            val hostAddress = addr.hostAddress ?: continue
                            val parts = hostAddress.split(".")
                            if (parts.size == 4) {
                                // Gateway IP on the USB tethering subnet (typically .1)
                                usbIps.add("${parts[0]}.${parts[1]}.${parts[2]}.1")
                            }
                        }
                    }
                }
            }
        } catch (_: Exception) {}
        return usbIps
    }

    private fun startSessionLoops(session: ScrDeckClientSession) {
        // Video reception loop
        Thread {
            while (activeSession != null) {
                try {
                    val chunk = session.pollVideoChunk(10u)
                    if (chunk != null) {
                        videoDecoder?.feedSample(chunk.payload, chunk.isKeyframe)
                    } else {
                        Thread.sleep(2)
                    }
                } catch (e: Exception) {
                    if (activeSession == null) break
                    Thread.sleep(10)
                }
            }
        }.apply {
            name = "ScrDeck-VideoReceiveLoop"
            isDaemon = true
            start()
        }

        // Incoming clipboard loop
        Thread {
            while (activeSession != null) {
                try {
                    val incoming = session.pollIncomingClipboard()
                    if (incoming != null) {
                        mainHandler.post { clipboardEventSink?.success(incoming) }
                    } else {
                        Thread.sleep(100)
                    }
                } catch (e: Exception) {
                    break
                }
            }
        }.apply {
            name = "ScrDeck-ClipboardReceiveLoop"
            isDaemon = true
            start()
        }
    }

    override fun onDestroy() {
        if (multicastLock?.isHeld == true) {
            multicastLock?.release()
        }
        multicastLock = null
        videoDecoder?.stop()
        deviceBrowser?.stop()
        activeSession?.disconnect()
        super.onDestroy()
    }
}
