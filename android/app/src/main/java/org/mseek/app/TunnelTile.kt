package org.mseek.app

import android.app.PendingIntent
import android.content.Intent
import android.net.VpnService
import android.os.Build
import android.os.Handler
import android.os.Looper
import kotlin.concurrent.thread
import mseek.control.v1.Control.*
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import android.widget.Toast

class TunnelTile : TileService() {
    private val main = Handler(Looper.getMainLooper())
    private var generation = 0

    private fun refresh(token: Int, connect: Boolean? = null) {
        if (generation != token) return
        thread {
            val result = runCatching {
                if (connect != null) Business.setConnected(connect)
                val query = command().setGetStatus(GetStatusRequest.getDefaultInstance()).build()
                val reply = Business.exchange("request", query.toByteArray(), 5000)
                reply != null && Response.parseFrom(reply).getStatus.state == RunState.RUN_STATE_RUNNING
            }
            main.post {
                if (generation == token) {
                    result.exceptionOrNull()?.let { Toast.makeText(this, it.message, Toast.LENGTH_LONG).show() }
                    update(if (result.getOrDefault(false)) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE)
                    main.postDelayed({ refresh(token) }, 1500)
                }
            }
        }
    }

    private fun update(value: Int) {
        qsTile?.apply { state = value; updateTile() }
    }

    override fun onStartListening() {
        super.onStartListening()
        update(Tile.STATE_UNAVAILABLE)
        Business.open(this)
        refresh(++generation)
    }

    override fun onClick() {
        super.onClick()
        when (qsTile?.state) {
            Tile.STATE_ACTIVE -> refresh(++generation, false)
            Tile.STATE_INACTIVE -> if (VpnService.prepare(this) == null) refresh(++generation, true) else {
                val intent = Intent(this, TileConsentActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (Build.VERSION.SDK_INT >= 34) startActivityAndCollapse(
                    PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE)
                ) else startActivityAndCollapse(intent)
            }
        }
    }

    override fun onStopListening() { generation++; super.onStopListening() }
}
