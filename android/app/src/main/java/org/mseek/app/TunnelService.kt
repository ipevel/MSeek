package org.mseek.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.PackageManager.NameNotFoundException
import android.net.ProxyInfo
import android.net.VpnService
import android.os.*
import mseek.control.v1.Control.*
import org.json.JSONObject
import java.io.File

internal object Core {
    init { System.loadLibrary("mseek") }

    @Volatile var service: VpnService? = null
    @JvmStatic fun protectSocket(fd: Int) = service?.protect(fd) == true
    external fun network(): String
    external fun attach(fd: Int, home: String, includeAll: Boolean): String?
    external fun request(data: ByteArray): ByteArray
    external fun detach()
}

class TunnelService : VpnService() {
    private val thread = HandlerThread("tunnel").apply { start() }
    private val worker = Handler(thread.looper)
    private val settings by lazy { getSharedPreferences("vpn", MODE_PRIVATE) }
    private var tun: ParcelFileDescriptor? = null
    private var phone = Bundle.EMPTY
    private val messenger = Messenger(Handler(thread.looper) { message ->
        if (message.sendingUid == Process.myUid()) receive(message)
        true
    })

    override fun onBind(intent: Intent) = if (intent.action == CONTROL) messenger.binder else super.onBind(intent)
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int) = START_NOT_STICKY

    private fun receive(message: Message) {
        val data = message.data
        if (message.what == STATUS) {
            phone = data
            if (tun != null && data.getString("phase") == "on") {
                startForeground(1, notification("Connected"))
            }
            return
        }
        if (message.what == SETTINGS) {
            val editor = settings.edit()
            for (key in data.keySet()) when (val value = data.get(key)) {
                is Boolean -> editor.putBoolean(key, value)
                is String -> editor.putString(key, value)
                is Int -> editor.putInt(key, value)
                is ArrayList<*> -> editor.putStringSet(key, value.filterIsInstance<String>().toSet())
            }
            editor.apply()
            return
        }
        val socket = data.getParcelable<ParcelFileDescriptor>(CONTROL) ?: return
        val operation = data.getString("operation")
        var preparing = false
        try {
            socket.transfer(data.getLong("deadline")) { input, output ->
                val bytes = input.frame(16 shl 20)
                val reply = when (operation) {
                    "prepare" -> {
                        if (tun == null) {
                            preparing = true
                            prepareTunnel(JSONObject(bytes.decodeToString()))
                        }
                        byteArrayOf(1)
                    }
                    "attached" -> if (tun == null) byteArrayOf() else byteArrayOf(1)
                    "stop" -> {
                        try {
                            if (tun != null) dispatch(command().setStop(StopRequest.getDefaultInstance()).build())
                        } finally { shutdown() }
                        byteArrayOf(1)
                    }
                    "request" -> if (tun == null) byteArrayOf() else {
                        val request = Request.parseFrom(bytes)
                        require(request.protocolVersion == VERSION)
                        val response = dispatch(withNetworkSettings(request))
                        if (request.hasStart() && !response.hasError()) startForeground(1, notification("Connected"))
                        response.toByteArray()
                    }
                    else -> error("Unknown operation")
                }
                output.frame(reply)
            }
        } catch (failure: Exception) {
            if (preparing) shutdown()
            android.util.Log.w("TunnelService", "Control operation failed: $operation", failure)
        }
    }

    private fun dispatch(request: Request): Response {
        val response = Response.parseFrom(Core.request(request.toByteArray()))
        check(response.protocolVersion == VERSION && response.id == request.id)
        return response
    }

    private fun withNetworkSettings(request: Request): Request {
        if (!request.hasStart() && !request.hasReload()) return request
        val level = settings.getString("level", "info")
        val patch = buildString {
            appendLine("log-level: $level")
            appendLine("keep-alive-interval: ${settings.getInt("keepAlive", 30)}")
            appendLine("tun: {udp-timeout: ${settings.getInt("udpTimeout", 30)}}")
            val quic = settings.getBoolean("blockQuic", false)
            val direct = !settings.getBoolean("forward", true)
            val ports = settings.getString("udpPorts", "").orEmpty().replace(" ", "").replace(',', '/')
            if (quic || direct || ports.isNotEmpty()) appendLine("prepend-rules:")
            if (ports.isNotEmpty()) {
                require(ports.matches(Regex("[0-9]{1,5}(-[0-9]{1,5})?(/[0-9]{1,5}(-[0-9]{1,5})?){0,27}"))) {
                    "Invalid UDP port list"
                }
                appendLine("  - AND,((NETWORK,UDP),(NOT,((DST-PORT,$ports)))),REJECT")
            }
            if (quic) appendLine("  - AND,((NETWORK,UDP),(DST-PORT,443)),REJECT")
            if (direct) appendLine("  - NETWORK,UDP,DIRECT")
        }
        val port = settings.getInt("localPort", 1082)
        val updated = request.toBuilder()
        if (request.hasStart()) {
            updated.setStart(request.start.toBuilder().addOverrides(patch)
                .setOptions(request.start.options.toBuilder().setMixedPort(port)))
        } else {
            updated.setReload(request.reload.toBuilder().addOverrides(patch)
                .setOptions(request.reload.options.toBuilder().setMixedPort(port)))
        }
        return updated.build()
    }

    private fun prepareTunnel(options: JSONObject) {
        check(prepare(this) == null) { "VPN permission required" }
        val all = options.getBoolean("includeAll") || settings.getBoolean("includeAll", false)
        val port = settings.getInt("localPort", 1082)
        val network = JSONObject(Core.network())
        val builder = Builder().setSession("MSeek").setMtu(network.getInt("mtu"))
            .addAddress(network.getString("ipv4_address"), network.getInt("ipv4_prefix_length"))
            .addDnsServer(network.getString("dns_server"))
            .addAddress(network.getString("ipv6_address"), network.getInt("ipv6_prefix_length"))
        val compat = settings.getBoolean("compat", false)
        if (compat) {
            check(Build.VERSION.SDK_INT >= 29 && port > 0 && !all) { "Proxy mode requires Android 10+, a local port and Include All off" }
            builder.setHttpProxy(ProxyInfo.buildDirectProxy("127.0.0.1", port))
            builder.addRoute(network.getString("dns_server"), 32)
        }
        builder.routeTraffic(settings.getBoolean("excludeLocal", true), routeIPv4 = !compat)
        builder.applyAppPolicy(options)
        startForegroundService(Intent(this, TunnelService::class.java))
        startForeground(1, notification("Connecting"))
        val descriptor = checkNotNull(builder.establish()) { "VPN permission revoked" }
        tun = descriptor
        Core.service = this
        Core.attach(descriptor.fd, File(filesDir, "core").path, all)?.let { error(it) }
    }

    private fun Builder.applyAppPolicy(options: JSONObject) {
        val mode = options.getString("mode")
        if (mode != "only" && mode != "except") return
        val packages = options.getJSONArray("packages")
        for (index in 0 until packages.length()) {
            val id = packages.getString(index)
            if (id == packageName) continue
            try {
                if (mode == "only") addAllowedApplication(id) else addDisallowedApplication(id)
            } catch (_: NameNotFoundException) { continue }
        }
    }

    private fun notification(text: String, ongoing: Boolean = true): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(NotificationChannel("vpn", "VPN", NotificationManager.IMPORTANCE_LOW))
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, "vpn").setContentTitle("MSeek").setContentText(text)
            .setContentIntent(open).setSmallIcon(R.drawable.tunnel).setOngoing(ongoing).apply {
                if (ongoing && phone.getBoolean("live") && phone.getString("phase") == "on") {
                    setSubText(listOf("region", "node").map { phone.getString(it, "") }.filter { it.isNotEmpty() }.joinToString(" · "))
                    val since = phone.getLong("since")
                    if (since > 0) setWhen(since).setUsesChronometer(true)
                }
            }.build()
    }

    private fun shutdown() {
        tun?.use {
            Core.detach()
            Core.service = null
        }
        tun = null
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        worker.post {
            if (tun != null && settings.getBoolean("guard", true) && level in TRIM_MEMORY_RUNNING_LOW..TRIM_MEMORY_RUNNING_CRITICAL) {
                if (level == TRIM_MEMORY_RUNNING_CRITICAL) dispatch(command().setCloseAllConnections(CloseAllConnectionsRequest.getDefaultInstance()).build())
                dispatch(command().setFlushDnsCache(FlushDNSCacheRequest.getDefaultInstance()).build())
            }
        }
    }

    override fun onRevoke() {
        worker.post {
            if (tun != null && settings.getBoolean("notifyDisconnect", true)) {
                getSystemService(NotificationManager::class.java).notify(2, notification("VPN permission revoked", false))
            }
            shutdown()
        }
    }

    override fun onDestroy() {
        worker.post { if (tun != null) shutdown() }
        thread.quitSafely()
        super.onDestroy()
    }
}
