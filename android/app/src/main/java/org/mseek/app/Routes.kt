package org.mseek.app

import android.net.VpnService
import java.net.InetAddress

internal fun VpnService.Builder.routeTraffic(excludeLocal: Boolean, routeIPv4: Boolean) {
    fun route(address: ByteArray, prefix: Int, omit: List<Pair<ByteArray, Int>>) {
        if (omit.isEmpty()) {
            addRoute(InetAddress.getByAddress(address), prefix)
            return
        }
        if (omit.any { it.second == prefix }) return
        val index = prefix / 8
        val mask = 128 shr (prefix % 8)
        val (lower, upper) = omit.partition { it.first[index].toInt() and mask == 0 }
        route(address, prefix + 1, lower)
        val next = address.clone()
        next[index] = (next[index].toInt() or mask).toByte()
        route(next, prefix + 1, upper)
    }

    fun family(size: Int, vararg local: Pair<String, Int>) {
        val omit = if (excludeLocal) local.map { InetAddress.getByName(it.first).address to it.second } else emptyList()
        route(ByteArray(size), 0, omit)
    }
    if (routeIPv4) family(4, "10.0.0.0" to 8, "172.16.0.0" to 12, "192.168.0.0" to 16, "169.254.0.0" to 16)
    family(16, "fc00::" to 7, "fe80::" to 10)
}
