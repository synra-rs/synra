package com.synra.app

import com.synra.app.bindings.Device
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class DestinationTest {
    private val target = Device("01", "Tablet", "mobile", true, true, false)

    @Test
    fun approvalRequiresTheSameReachablePairedDevice() {
        val sameName = target.copy(id = "02")
        for (ineligible in listOf(
            target.copy(nearby = false),
            target.copy(paired = false),
            target.copy(blocked = true),
        )) {
            assertNotNull(destinationError(listOf(sameName, ineligible), target.id))
        }
        assertNotNull(destinationError(listOf(sameName), target.id))
        assertNull(destinationError(listOf(sameName, target), target.id))
    }

    @Test
    fun failedReadAndMissingPeerNeedDifferentRecovery() {
        val readError = destinationError(null, target.id)
        val missing = destinationError(emptyList(), target.id)
        assertNotNull(readError)
        assertNotNull(missing)
        assertNotEquals(readError, missing)
    }
}
