package org.mseek.app

import android.app.Activity
import android.app.StatusBarManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.graphics.drawable.Icon
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.net.VpnService
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import android.view.View
import android.widget.Toast
import com.longbridge.nsh.NshView
import kotlin.concurrent.thread

private const val VPN_PERMISSION = 2

open class MainActivity : Activity() {
    private lateinit var nsh: NshView
    private val channel get() = Business.channel
    private var firstStatus = true
    private var permissionPending = false
    private var tileStart = false
    private val sensors by lazy { getSystemService(SensorManager::class.java) }
    private val hinge by lazy { if (Build.VERSION.SDK_INT >= 30) sensors?.getDefaultSensor(Sensor.TYPE_HINGE_ANGLE) else null }
    private var hingeAngle: Float? = null
    private var posture: Map<String, Any> = emptyMap()
    private val hingeListener = object : SensorEventListener {
        override fun onSensorChanged(event: SensorEvent) {
            hingeAngle = event.values.firstOrNull()
            reportPosture()
        }
        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        tileStart = this is TileConsentActivity && state == null
        permissionPending = state?.getBoolean("permissionPending") == true
        if (Build.VERSION.SDK_INT >= 30) window.setDecorFitsSystemWindows(false)
        else window.decorView.systemUiVisibility = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or
            View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        Business.open(this)
        nsh = NshView(this)
        nsh.setErrorListener { Log.e("NSH", it) }
        nsh.handle("tunnel-settings") { value, _ ->
            val options = value as Map<*, *>
            val proxy = options["proxy"] as? Map<*, *>
            val tcp = options["tcp"] as? Map<*, *>
            val udp = options["udp"] as? Map<*, *>
            channel.settings(Bundle().apply {
                for (key in listOf("excludeLocal", "includeAll", "notifyDisconnect")) {
                    (options[key] as? Boolean)?.let { putBoolean(key, it) }
                }
                val port = (proxy?.get("localPort") as? Number)?.toInt() ?: 0
                putInt("localPort", if (port in 1..65535) port else 0)
                putBoolean("compat", proxy?.get("compat") == true)
                putBoolean("forward", udp?.get("forward") != false)
                putBoolean("blockQuic", udp?.get("blockQuic") == true)
                putString("udpPorts", (udp?.get("ports") as? String).orEmpty().trim())
                putInt("udpTimeout", (udp?.get("timeout") as? Number)?.toInt() ?: 30)
                putInt("keepAlive", (tcp?.get("keepAlive") as? Number)?.toInt() ?: 30)
            })
        }
        nsh.handle("diagnostics-settings") { value, _ ->
            val options = value as Map<*, *>
            channel.settings(Bundle().apply {
                putBoolean("guard", options["guard"] != false)
                val level = options["level"] as? String
                if (level in listOf("debug", "info", "warning", "error")) putString("level", level)
            })
        }
        nsh.handle("vpn-permission") { _, _ -> requestPermission() }
        nsh.handle("vpn-settings") { _, _ ->
            try {
                startActivity(Intent(Settings.ACTION_VPN_SETTINGS))
            } catch (_: ActivityNotFoundException) {
                startActivity(Intent(Settings.ACTION_WIRELESS_SETTINGS))
            }
        }
        nsh.handle("qs-tile") { _, _ -> requestTile() }
        nsh.handle("per-app") { value, _ ->
            val options = value as Map<*, *>
            val apps = (options["apps"] as List<*>).filterIsInstance<String>() - packageName
            channel.settings(Bundle().apply {
                putString("perAppMode", options["mode"] as String)
                putStringArrayList("perAppPackages", ArrayList(apps))
            })
        }
        nsh.handle("installed-apps") { _, reply ->
            thread {
                val result = runCatching { installedApps() }
                runOnUiThread {
                    if (!isDestroyed) result.fold({ reply.resolve(it) }, { reply.reject("Cannot list installed apps") })
                }
            }
        }
        nsh.handle("status") { data, _ -> posted(data as Map<*, *>) }
        nsh.handle("posture") { _, reply -> reply.resolve(posture) }
        setContentView(nsh)
        if (BuildConfig.NSH_DEV) nsh.connectDevServer("ws://127.0.0.1:8790/ws")
        else nsh.loadAssetBundle("nsh")
        if (state == null && intent?.action == Intent.ACTION_VIEW) nsh.handleUrlSchemeIntent(intent)
    }

    private fun installedApps(): List<Map<String, Any>> {
        val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
        fun system(app: ApplicationInfo) = app.flags and ApplicationInfo.FLAG_SYSTEM != 0
            && app.flags and ApplicationInfo.FLAG_UPDATED_SYSTEM_APP == 0
            && (app.packageName == "android" || app.packageName.startsWith("com.android."))
            && app.packageName != "com.android.chrome"
        return packageManager.queryIntentActivities(launcher, 0)
            .map { it.activityInfo.applicationInfo }
            .filterNot { it.packageName == packageName }
            .distinctBy { it.packageName }
            .map { app -> mapOf("id" to app.packageName, "name" to app.loadLabel(packageManager).toString(),
                "system" to system(app)) }
    }

    private fun requestTile() {
        fun report(result: String) {
            if (!isDestroyed) nsh.send("qs-tile", mapOf("result" to result))
        }
        if (Build.VERSION.SDK_INT < 33) return report("unsupported")
        val manager = getSystemService(StatusBarManager::class.java) ?: return report("failed")
        try {
            manager.requestAddTileService(ComponentName(this, TunnelTile::class.java), "MSeek",
                Icon.createWithResource(this, R.drawable.tunnel), mainExecutor) { code ->
                report(when (code) {
                    StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ADDED -> "added"
                    StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_ALREADY_ADDED -> "present"
                    StatusBarManager.TILE_ADD_REQUEST_RESULT_TILE_NOT_ADDED -> "dismissed"
                    else -> "failed"
                })
            }
        } catch (_: SecurityException) { report("failed") }
    }

    private fun posted(data: Map<*, *>) {
        channel.report(Bundle().apply {
            for (key in listOf("phase", "mode", "region", "node", "subscription")) {
                putString(key, (data[key] as? String)?.take(256))
            }
            putLong("since", (data["since"] as? Number)?.toLong() ?: 0L)
            putBoolean("live", data["live"] == true)
        })
        if (!firstStatus) return
        firstStatus = false
        reportPermission(VpnService.prepare(this) == null)
        if (tileStart) thread {
            runCatching { Business.setConnected(true) }.onFailure { failure ->
                runOnUiThread { Toast.makeText(this, failure.message, Toast.LENGTH_LONG).show() }
            }
        }
    }

    fun requestPermission() {
        if (permissionPending) return
        val intent = VpnService.prepare(this)
        if (intent == null) {
            Business.permissionResult(true)
            reportPermission(true)
        } else {
            startActivityForResult(intent, VPN_PERMISSION)
            permissionPending = true
        }
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != VPN_PERMISSION) return
        permissionPending = false
        Business.permissionResult(resultCode == RESULT_OK)
        reportPermission(resultCode == RESULT_OK)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        outState.putBoolean("permissionPending", permissionPending)
        super.onSaveInstanceState(outState)
    }

    private fun reportPermission(allowed: Boolean) {
        nsh.send("vpn-permission", mapOf("state" to if (allowed) "allowed" else "denied"))
    }

    override fun onResume() {
        super.onResume()
        reportPermission(VpnService.prepare(this) == null)
        hinge?.let { sensors?.registerListener(hingeListener, it, SensorManager.SENSOR_DELAY_UI) }
    }

    override fun onPause() {
        sensors?.unregisterListener(hingeListener)
        super.onPause()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        reportPosture()
    }

    override fun onMultiWindowModeChanged(inMultiWindow: Boolean, newConfig: Configuration) {
        super.onMultiWindowModeChanged(inMultiWindow, newConfig)
        reportPosture()
    }

    private fun currentPosture(): Map<String, Any> {
        val angle = hingeAngle ?: return emptyMap()
        if (Build.VERSION.SDK_INT < 30 || angle < 30f) return emptyMap()
        val display = windowManager.maximumWindowMetrics.bounds
        val window = windowManager.currentWindowMetrics.bounds
        val density = resources.displayMetrics.density
        val down = display.width() >= display.height()
        val at = ((if (down) display.centerX() - window.left else display.centerY() - window.top) / density).toDouble()
        val span = (if (down) window.width() else window.height()) / density
        if (at <= 0 || at >= span) return emptyMap()
        return mapOf("axis" to if (down) "vertical" else "horizontal", "at" to at, "half" to (angle < 150f))
    }

    private fun reportPosture() {
        val now = currentPosture()
        if (now == posture) return
        posture = now
        if (::nsh.isInitialized && !isDestroyed) nsh.send("posture", now)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        if (intent.action == Intent.ACTION_VIEW) nsh.handleUrlSchemeIntent(intent)
    }

    override fun onStart() {
        super.onStart()
        Business.activity = this
        Business.setForeground(true)
    }

    override fun onStop() {
        if (Business.activity === this) {
            Business.activity = null
            Business.setForeground(false)
        }
        super.onStop()
    }

    override fun onBackPressed() { if (!nsh.handleBack()) super.onBackPressed() }
    override fun onDestroy() { nsh.destroy(); super.onDestroy() }
}

class TileConsentActivity : MainActivity()
