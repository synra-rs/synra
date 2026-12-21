package com.synra.app

import org.junit.Assert.*
import org.junit.Test

class DeviceLinkTest {
    private val id = "abcdef01-2345-4678-9abc-123456789abc"
    private val other = "456789ab-1234-4123-8123-0123456789ab"
    @Test
    fun linkActionsExpireAcrossReplacementAndRedelivery() {
        val links = DeviceLinks()
        links.offer(id)
        val first = links.screen.value!!
        links.offer(null)
        links.offer(id)
        assertSame(first, links.screen.value)
        links.offer(other)
        assertFalse(links.dismiss(first))
        assertEquals(other, links.screen.value?.id)
        assertTrue(links.dismiss(links.screen.value!!))
        links.offer(id)
        assertFalse(links.dismiss(first))
        assertEquals(id, links.screen.value?.id)
    }
}
