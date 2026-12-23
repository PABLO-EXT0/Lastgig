package com.lastgig.android.block

import java.net.InetAddress

/** An address block, as VpnService.Builder.addRoute takes it. */
data class Route(val address: String, val prefix: Int)

/**
 * What a paused app may still reach, by not being routed into the VPN: private,
 * link-local, loopback, multicast and broadcast addresses.
 */
private val LOCAL_V4 = listOf(
    Route("0.0.0.0", 8),
    Route("10.0.0.0", 8),
    Route("127.0.0.0", 8),
    Route("169.254.0.0", 16),
    Route("172.16.0.0", 12),
    Route("192.168.0.0", 16),
    Route("224.0.0.0", 3),
)

/** All of IPv4 except [LOCAL_V4]. */
fun internetRoutesV4(): List<Route> {
    val local = LOCAL_V4.map { toLong(it.address) to it.prefix }
    val routes = mutableListOf<Route>()
    fun split(base: Long, prefix: Int) {
        val last = base + (1L shl (32 - prefix)) - 1
        var cut = false
        for ((from, bits) in local) {
            val to = from + (1L shl (32 - bits)) - 1
            if (from <= base && last <= to) return
            if (from <= last && base <= to) cut = true
        }
        if (!cut) {
            routes.add(Route(toText(base), prefix))
            return
        }
        split(base, prefix + 1)
        split(base + (1L shl (31 - prefix)), prefix + 1)
    }
    split(0, 0)
    return routes
}

/**
 * Public IPv6, and the prefixes a mobile network uses to reach IPv4. Link-local,
 * unique-local and multicast stay outside. A home device reached by a public
 * IPv6 address is cut off too: it looks like any other internet address.
 */
fun internetRoutesV6(): List<Route> = listOf(
    Route("2000::", 3),
    Route("64:ff9b::", 96),
    Route("64:ff9b:1::", 48),
)

private fun toLong(address: String): Long =
    InetAddress.getByName(address).address.fold(0L) { sum, byte -> (sum shl 8) or (byte.toLong() and 0xff) }

private fun toText(value: Long): String =
    listOf(24, 16, 8, 0).joinToString(".") { ((value shr it) and 0xff).toString() }
