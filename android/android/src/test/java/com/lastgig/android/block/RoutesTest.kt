package com.lastgig.android.block

import java.net.InetAddress
import org.junit.Assert.assertEquals
import org.junit.Test

class RoutesTest {
    private fun number(address: String): Long =
        InetAddress.getByName(address).address.fold(0L) { sum, byte -> (sum shl 8) or (byte.toLong() and 0xff) }

    private fun routed(address: String): Int = internetRoutesV4().count {
        number(address) shr (32 - it.prefix) == number(it.address) shr (32 - it.prefix)
    }

    @Test
    fun homeAddressesStayOutside() {
        for (address in listOf("10.0.0.1", "172.16.0.1", "172.31.255.255", "192.168.1.1", "169.254.9.9", "127.0.0.1", "224.0.0.251", "255.255.255.255")) {
            assertEquals(address, 0, routed(address))
        }
    }

    @Test
    fun internetAddressesAreRoutedOnce() {
        for (address in listOf("1.1.1.1", "8.8.8.8", "9.255.255.255", "11.0.0.0", "100.64.0.1", "172.15.255.255", "172.32.0.0", "192.167.255.255", "192.169.0.0", "223.255.255.255")) {
            assertEquals(address, 1, routed(address))
        }
    }

    @Test
    fun nothingButTheLocalBlocksIsLeftOut() {
        val covered = internetRoutesV4().sumOf { 1L shl (32 - it.prefix) }
        val local = 3L * (1L shl 24) + (1L shl 16) + (1L shl 20) + (1L shl 16) + (1L shl 29)
        assertEquals((1L shl 32) - local, covered)
    }
}
