package com.synra.app

import com.synra.app.bindings.SendProblem
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class DestinationTest {
    @Test
    fun distinctProblemsExplainWhyTheOfferCannotBeConfirmed() {
        assertNull(destinationError(null))
        val messages = SendProblem.entries.map { destinationError(it) }
        messages.forEach { assertNotNull(it) }
        assertNotEquals(destinationError(SendProblem.UNAVAILABLE), destinationError(SendProblem.OFFLINE))
        org.junit.Assert.assertEquals(messages.size, messages.toSet().size)
    }
}
