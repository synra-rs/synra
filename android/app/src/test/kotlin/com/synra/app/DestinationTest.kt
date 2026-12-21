package com.synra.app

import com.synra.app.bindings.Device
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class DestinationTest {
    private val target = Device("01", "Tablet", "mobile", true, DeviceGroup.PAIRED)

    @Test
    fun approvalRequiresTheSameReachablePairedDevice() {
        val sameName = target.copy(id = "02")
        for (ineligible in listOf(
            target.copy(name = "Renamed"),
            target.copy(nearby = false),
            target.copy(group = DeviceGroup.NEARBY),
            target.copy(group = DeviceGroup.BLOCKED),
        )) {
            assertNotNull(destinationError(listOf(sameName, ineligible), target.id, target.name))
        }
        assertNotNull(destinationError(listOf(sameName), target.id, target.name))
        assertNull(destinationError(listOf(sameName, target), target.id, target.name))
    }

    @Test
    fun failedReadAndMissingPeerNeedDifferentRecovery() {
        val readError = destinationError(null, target.id, target.name)
        val missing = destinationError(emptyList(), target.id, target.name)
        assertNotNull(readError)
        assertNotNull(missing)
        assertNotEquals(readError, missing)
    }
}
