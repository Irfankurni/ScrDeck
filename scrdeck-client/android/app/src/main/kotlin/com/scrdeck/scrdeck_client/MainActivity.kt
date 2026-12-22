package com.scrdeck.scrdeck_client

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbAccessory
import android.hardware.usb.UsbManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.util.Log
import android.view.WindowManager
import androidx.annotation.NonNull
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.Closeable
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketAddress
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference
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
        private const val SESSION_CHANNEL = "com.scrdeck/session"
        private const val ADB_TUNNEL_HOST = "127.0.0.1"
        private const val ADB_TUNNEL_PORT = 7879
        private const val AOA_TUNNEL_PORT = 7880
        private const val ACTION_USB_PERMISSION = "com.scrdeck.scrdeck_client.USB_ACCESSORY_PERMISSION"
        private const val MAX_TUNNEL_PACKET_BYTES = 65_507
    }

    private var methodChannel: MethodChannel? = null
    private var telemetryEventSink: EventChannel.EventSink? = null
    private var clipboardEventSink: EventChannel.EventSink? = null
    private var discoveryEventSink: EventChannel.EventSink? = null
    private var sessionEventSink: EventChannel.EventSink? = null

    private var videoDecoder: MediaCodecVideoDecoder? = null
    private var activeSession: ScrDeckClientSession? = null
    private var deviceBrowser: FfiDeviceBrowser? = null
    private var multicastLock: android.net.wifi.WifiManager.MulticastLock? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private val usbBridgeRunning = AtomicBoolean(false)
    private var usbBridgeCloseable: Closeable? = null
    private var usbBridgeUdp: DatagramSocket? = null
    private var usbPermissionLatch: CountDownLatch? = null
    private var usbReceiverRegistered = false

    private val usbReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            when (intent?.action) {
                ACTION_USB_PERMISSION -> {
                    usbPermissionLatch?.countDown()
                }
                UsbManager.ACTION_USB_ACCESSORY_DETACHED -> {
                    if (usbBridgeCloseable is ParcelFileDescriptor) {
                        stopUsbBridge()
                    }
                }
            }
        }
    }

    override fun configureFlutterEngine(@NonNull flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        registerUsbReceiver()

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

        EventChannel(flutterEngine.dartExecutor.binaryMessenger, SESSION_CHANNEL).setStreamHandler(
            object : EventChannel.StreamHandler {
                override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                    sessionEventSink = events
                }
                override fun onCancel(arguments: Any?) {
                    sessionEventSink = null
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
                val pin = call.argument<String>("pin")
                val fingerprint = call.argument<String>("fp")
                val width = (call.argument<Int>("width") ?: 1920).toUInt()
                val height = (call.argument<Int>("height") ?: 1080).toUInt()
                val scale = (call.argument<Double>("scale")?.toFloat() ?: resources.displayMetrics.density)
                val deviceName = call.argument<String>("deviceName") ?: "${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}"
                val modeStr = call.argument<String>("mode") ?: "extend"
                val displayMode = parseDisplayMode(modeStr)

                Thread {
                    try {
                        stopUsbBridge()
                        var connectPort = port

                        // Bridge local QUIC UDP over either Direct USB AOA (no USB debugging) or ADB reverse TCP
                        if (ip == ADB_TUNNEL_HOST && port == AOA_TUNNEL_PORT) {
                            connectPort = startAoaBridge()
                            Log.i(TAG, "Started Direct USB AOA bridge on 127.0.0.1:$connectPort")
                        } else if (ip == ADB_TUNNEL_HOST && port == ADB_TUNNEL_PORT) {
                            connectPort = startUsbBridge(ip, port)
                            Log.i(TAG, "Started ADB USB UDP<->TCP bridge on 127.0.0.1:$connectPort -> $ip:$port")
                        }

                        // UniFFI Connect Session
                        val session = ScrDeckClientSession.connect(
                            hostIp = ip,
                            hostPort = connectPort.toUShort(),
                            deviceName = deviceName,
                            screenWidth = width,
                            screenHeight = height,
                            scaleFactor = scale,
                            displayMode = displayMode,
                            pairingPin = pin,
                            expectedFingerprint = fingerprint
                        )
                        activeSession = session

                        // Start receiving video chunks (skipped in Input-Only) and incoming clipboard
                        startSessionLoops(session, enableVideo = displayMode != FfiDisplayMode.INPUT_ONLY)
                        mainHandler.post { result.success(true) }
                    } catch (e: Exception) {
                        Log.e(TAG, "UniFFI connect failed to $ip:$port: ${e.message}", e)
                        stopUsbBridge()
                        activeSession = null
                        mainHandler.post { result.error("CONNECT_FAILED", e.message ?: "Connection failed", null) }
                    }
                }.start()
            }

            "setDisplayMode" -> {
                val modeStr = call.argument<String>("mode") ?: "extend"
                val displayMode = parseDisplayMode(modeStr)
                try {
                    if (displayMode != FfiDisplayMode.INPUT_ONLY) {
                        videoDecoder?.requestKeyframeSync(flushDecoder = true)
                    }
                    activeSession?.setDisplayMode(displayMode)
                    result.success(true)
                } catch (e: Exception) {
                    result.success(false)
                }
            }

            "disconnect" -> {
                try {
                    applyKeepScreenOn(false)
                    activeSession?.disconnect()
                    activeSession = null
                    stopUsbBridge()
                    videoDecoder?.stop()
                    videoDecoder = null
                    result.success(true)
                } catch (e: Exception) {
                    result.success(true)
                }
            }

            "setKeepScreenOn" -> {
                val enabled = call.argument<Boolean>("enabled") ?: false
                applyKeepScreenOn(enabled)
                result.success(true)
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
                Thread {
                    val isUsb = try {
                        findScrDeckAccessory() != null || isAdbTunnelReachable() || checkArpForUsbHosts().isNotEmpty()
                    } catch (_: Exception) {
                        false
                    }
                    mainHandler.post { result.success(isUsb) }
                }.start()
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
                                // 0. Direct USB AOA Accessory (works with USB Debugging OFF)
                                if (findScrDeckAccessory() != null) {
                                    val key = "$ADB_TUNNEL_HOST:$AOA_TUNNEL_PORT"
                                    if (seen.add(key)) {
                                        discoveredList.add(
                                            0,
                                            mapOf(
                                                "id" to "usb-aoa",
                                                "name" to "Host PC (USB • Direct AOA)",
                                                "ip" to ADB_TUNNEL_HOST,
                                                "port" to AOA_TUNNEL_PORT,
                                                "osType" to "Direct USB",
                                                "isUsb" to true,
                                                "latency" to 1.2
                                            )
                                        )
                                        val snapshot = ArrayList(discoveredList)
                                        mainHandler.post { discoveryEventSink?.success(snapshot) }
                                    }
                                }

                                // 1. Check for ADB USB tunnel (`adb reverse tcp:7879 tcp:7879`)
                                if (isAdbTunnelReachable()) {
                                    val key = "$ADB_TUNNEL_HOST:$ADB_TUNNEL_PORT"
                                    if (seen.add(key)) {
                                        discoveredList.add(
                                            0,
                                            mapOf(
                                                "id" to "usb-adb",
                                                "name" to "Host PC (USB • ADB)",
                                                "ip" to ADB_TUNNEL_HOST,
                                                "port" to ADB_TUNNEL_PORT,
                                                "osType" to "USB Tunnel",
                                                "isUsb" to true,
                                                "latency" to 1.5
                                            )
                                        )
                                        val snapshot = ArrayList(discoveredList)
                                        mainHandler.post { discoveryEventSink?.success(snapshot) }
                                    }
                                }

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
                                // Gateway IP on the USB tethering subnet (skip if device itself owns .1)
                                val candidate = "${parts[0]}.${parts[1]}.${parts[2]}.1"
                                if (candidate != hostAddress) {
                                    usbIps.add(candidate)
                                }
                            }
                        }
                    }
                }
            }
        } catch (_: Exception) {}
        return usbIps
    }

    private fun isAdbTunnelReachable(): Boolean {
        return try {
            Socket().use { sock ->
                sock.connect(InetSocketAddress(ADB_TUNNEL_HOST, ADB_TUNNEL_PORT), 150)
                true
            }
        } catch (_: Exception) {
            false
        }
    }

    private fun registerUsbReceiver() {
        if (usbReceiverRegistered) return
        val filter = IntentFilter().apply {
            addAction(ACTION_USB_PERMISSION)
            addAction(UsbManager.ACTION_USB_ACCESSORY_DETACHED)
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            registerReceiver(usbReceiver, filter, Context.RECEIVER_EXPORTED)
        } else {
            @Suppress("DEPRECATION")
            registerReceiver(usbReceiver, filter)
        }
        usbReceiverRegistered = true
    }

    private fun findScrDeckAccessory(): UsbAccessory? {
        val usbManager = applicationContext.getSystemService(Context.USB_SERVICE) as? UsbManager ?: return null
        val list = usbManager.accessoryList ?: return null
        return list.firstOrNull {
            it.manufacturer.equals("ScrDeck", ignoreCase = true) ||
                it.model.contains("ScrDeck", ignoreCase = true)
        } ?: list.singleOrNull()
    }

    private fun startAoaBridge(): Int {
        val usbManager = applicationContext.getSystemService(Context.USB_SERVICE) as? UsbManager
            ?: throw IllegalStateException("Android UsbManager service unavailable")
        val accessory = findScrDeckAccessory()
            ?: throw IllegalStateException("ScrDeck USB accessory not attached")

        if (!usbManager.hasPermission(accessory)) {
            val latch = CountDownLatch(1)
            usbPermissionLatch = latch
            val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                PendingIntent.FLAG_MUTABLE
            } else {
                0
            }
            val pi = PendingIntent.getBroadcast(
                this,
                0,
                Intent(ACTION_USB_PERMISSION).apply { setPackage(packageName) },
                flags
            )
            usbManager.requestPermission(accessory, pi)
            latch.await(15, TimeUnit.SECONDS)
            usbPermissionLatch = null
        }

        if (!usbManager.hasPermission(accessory)) {
            throw SecurityException("USB Accessory permission denied by user")
        }

        val pfd: ParcelFileDescriptor = usbManager.openAccessory(accessory)
            ?: throw IllegalStateException("Failed to open USB Accessory file descriptor")
        val fd = pfd.fileDescriptor
        return startFramedStreamBridge(FileInputStream(fd), FileOutputStream(fd), pfd)
    }

    private fun startUsbBridge(tcpHost: String, tcpPort: Int): Int {
        val tcpSocket = Socket().apply {
            tcpNoDelay = true
            connect(InetSocketAddress(tcpHost, tcpPort), 1000)
        }
        return startFramedStreamBridge(tcpSocket.getInputStream(), tcpSocket.getOutputStream(), tcpSocket)
    }

    private fun startFramedStreamBridge(
        rawIn: InputStream,
        rawOut: OutputStream,
        transportCloseable: Closeable
    ): Int {
        val udpSocket = DatagramSocket(0, InetAddress.getByName("127.0.0.1"))
        val localUdpPort = udpSocket.localPort

        usbBridgeCloseable = transportCloseable
        usbBridgeUdp = udpSocket
        usbBridgeRunning.set(true)

        val clientUdpAddr = AtomicReference<SocketAddress?>(null)

        // Local QUIC UDP -> Host USB/TCP stream
        Thread {
            val recvBuf = ByteArray(MAX_TUNNEL_PACKET_BYTES)
            val frameBuf = ByteArray(2 + MAX_TUNNEL_PACKET_BYTES)
            val pkt = DatagramPacket(recvBuf, recvBuf.size)
            try {
                while (usbBridgeRunning.get() && usbBridgeCloseable === transportCloseable) {
                    udpSocket.receive(pkt)
                    clientUdpAddr.compareAndSet(null, pkt.socketAddress)
                    val len = pkt.length
                    if (len in 1..MAX_TUNNEL_PACKET_BYTES) {
                        frameBuf[0] = ((len ushr 8) and 0xFF).toByte()
                        frameBuf[1] = (len and 0xFF).toByte()
                        System.arraycopy(recvBuf, 0, frameBuf, 2, len)
                        rawOut.write(frameBuf, 0, 2 + len)
                        rawOut.flush()
                    }
                }
            } catch (e: Exception) {
                if (usbBridgeRunning.get() && usbBridgeCloseable === transportCloseable) {
                    Log.w(TAG, "USB stream writer stopped: ${e.message}")
                }
            } finally {
                try { transportCloseable.close() } catch (_: Exception) {}
                try { udpSocket.close() } catch (_: Exception) {}
            }
        }.apply {
            name = "ScrDeck-UsbUdpToStream"
            isDaemon = true
            start()
        }

        // Host USB/TCP stream -> Local QUIC UDP
        // Read in 16KB chunks: Android `/dev/usb_accessory` (`f_accessory`) requires buffer reads >= max USB packet
        // (1-byte reads from DataInputStream cause -EOVERFLOW/hangs).
        Thread {
            val readBuf = ByteArray(16_384)
            var accum = ByteArray(128 * 1024)
            var accumLen = 0
            try {
                while (usbBridgeRunning.get() && usbBridgeCloseable === transportCloseable) {
                    val n = rawIn.read(readBuf)
                    if (n < 0) break
                    if (n == 0) continue

                    if (accumLen + n > accum.size) {
                        accum = accum.copyOf((accumLen + n).coerceAtLeast(accum.size * 2))
                    }
                    System.arraycopy(readBuf, 0, accum, accumLen, n)
                    accumLen += n

                    var offset = 0
                    while (accumLen - offset >= 2) {
                        val len = ((accum[offset].toInt() and 0xFF) shl 8) or (accum[offset + 1].toInt() and 0xFF)
                        if (len !in 1..MAX_TUNNEL_PACKET_BYTES) {
                            throw IllegalStateException("Invalid framed USB packet length: $len")
                        }
                        if (accumLen - offset < 2 + len) break
                        val target = clientUdpAddr.get()
                        if (target != null) {
                            udpSocket.send(DatagramPacket(accum, offset + 2, len, target))
                        }
                        offset += 2 + len
                    }

                    if (offset > 0) {
                        val remaining = accumLen - offset
                        if (remaining > 0) {
                            System.arraycopy(accum, offset, accum, 0, remaining)
                        }
                        accumLen = remaining
                    }
                }
            } catch (e: Exception) {
                if (usbBridgeRunning.get() && usbBridgeCloseable === transportCloseable) {
                    Log.w(TAG, "USB stream reader stopped: ${e.message}")
                }
            } finally {
                try { transportCloseable.close() } catch (_: Exception) {}
                try { udpSocket.close() } catch (_: Exception) {}
            }
        }.apply {
            name = "ScrDeck-UsbStreamToUdp"
            isDaemon = true
            start()
        }

        return localUdpPort
    }

    private fun stopUsbBridge() {
        usbBridgeRunning.set(false)
        try {
            usbBridgeCloseable?.close()
        } catch (_: Exception) {}
        try {
            usbBridgeUdp?.close()
        } catch (_: Exception) {}
        usbBridgeCloseable = null
        usbBridgeUdp = null
    }

    private fun parseDisplayMode(mode: String): FfiDisplayMode {
        return when (mode) {
            "mirror" -> FfiDisplayMode.MIRROR
            "inputOnly", "input_only", "input" -> FfiDisplayMode.INPUT_ONLY
            else -> FfiDisplayMode.EXTEND
        }
    }

    private fun startSessionLoops(session: ScrDeckClientSession, enableVideo: Boolean = true) {
        // Video reception loop: skipped completely in Input-Only mode to save battery & CPU.
        if (enableVideo) {
            Thread {
                try {
                    android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_URGENT_DISPLAY)
                } catch (_: Exception) {}

                var lastFrameId = 0L
                while (activeSession === session) {
                    try {
                        val chunk = session.pollVideoChunk(16u)
                        if (chunk != null) {
                            val fid = chunk.frameId.toLong()
                            if (lastFrameId != 0L && fid != lastFrameId + 1L) {
                                // Frame gap (mode switch or dropped datagram): flush stale DPB and wait for IDR
                                videoDecoder?.requestKeyframeSync(flushDecoder = true)
                            }
                            lastFrameId = fid
                            videoDecoder?.feedSample(chunk.payload, chunk.isKeyframe)
                        }
                    } catch (e: ScrDeckException.SessionClosed) {
                        handleRemoteDisconnect(session)
                        break
                    } catch (e: Exception) {
                        if (activeSession !== session || !session.isConnected()) {
                            handleRemoteDisconnect(session)
                            break
                        }
                        Thread.sleep(10)
                    }
                }
            }.apply {
                name = "ScrDeck-VideoReceiveLoop"
                isDaemon = true
                start()
            }
        }

        // Incoming clipboard & connection-liveness loop (runs in both Video and Input-Only modes)
        Thread {
            while (activeSession === session) {
                try {
                    if (!session.isConnected()) {
                        handleRemoteDisconnect(session)
                        break
                    }
                    val incoming = session.pollIncomingClipboard()
                    if (incoming != null) {
                        mainHandler.post { clipboardEventSink?.success(incoming) }
                    } else {
                        Thread.sleep(100)
                    }
                } catch (e: Exception) {
                    handleRemoteDisconnect(session)
                    break
                }
            }
        }.apply {
            name = "ScrDeck-ClipboardReceiveLoop"
            isDaemon = true
            start()
        }
    }

    private fun handleRemoteDisconnect(session: ScrDeckClientSession) {
        mainHandler.post {
            if (activeSession !== session) return@post
            Log.i(TAG, "Desktop host closed connection; closing mobile session")
            applyKeepScreenOn(false)
            try { session.disconnect() } catch (_: Exception) {}
            activeSession = null
            stopUsbBridge()
            videoDecoder?.stop()
            videoDecoder = null
            sessionEventSink?.success("closed")
        }
    }

    private fun applyKeepScreenOn(enabled: Boolean) {
        mainHandler.post {
            if (enabled) {
                window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            } else {
                window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            }
        }
    }

    override fun onDestroy() {
        applyKeepScreenOn(false)
        if (usbReceiverRegistered) {
            try { unregisterReceiver(usbReceiver) } catch (_: Exception) {}
            usbReceiverRegistered = false
        }
        if (multicastLock?.isHeld == true) {
            multicastLock?.release()
        }
        multicastLock = null
        videoDecoder?.stop()
        deviceBrowser?.stop()
        activeSession?.disconnect()
        stopUsbBridge()
        super.onDestroy()
    }
}
