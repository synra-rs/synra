package com.synra.app

import com.synra.app.bindings.Device
import org.junit.Assert.*
import org.junit.Test

class DeviceLinkTest {
    private val id = "abcdef01-2345-4678-9abc-123456789abc"
    private val other = "456789ab-1234-4123-8123-0123456789ab"
    private val link = "synra://device?id=$id"

    @Test
    fun acceptsOnlyTheDesktopFormat() {
        assertEquals(link, deviceLink(id))
        assertEquals(id, parseDeviceLink(link))
        assertEquals(id, parseDeviceLink("SYNRA://DEVICE/?id=$id"))
        for (raw in listOf(
            "synra://device?id=00000000-0000-0000-0000-000000000000",
            "synra://device?id=${id.uppercase()}",
            "synra://device?ID=$id",
            "synra://user@device?id=$id",
            "synra://device//?id=$id",
            "synra://device/pair?id=$id",
            "synra://device?id=%61${id.drop(1)}",
            "ſynra://device?id=$id",
            "$link&id=$id", "$link&pair=true", "$link#pair", "$link\n", "$link ",
        )) assertNull(raw, parseDeviceLink(raw))
    }

    @Test
    fun matchingAnIdCannotSelectAnImpersonatingNameOrPlatform() {
        val target = Device(id, "Laptop", "desktop", true, false, false)
        val devices = listOf(target.copy(id = other, name = id, platform = id), target)
        assertEquals(listOf(target), filterDevices(devices, DeviceGroup.ALL, id))
        assertTrue(filterDevices(devices, DeviceGroup.PAIRED, id).isEmpty())
        assertEquals(devices, filterDevices(devices, DeviceGroup.ALL, "abcdef01"))
    }

    @Test
    fun linkActionsExpireAcrossReplacementAndRedelivery() {
        val links = DeviceLinks()
        links.offer(link)
        val first = links.screen.value!!
        links.offer("synra://device?id=bad")
        links.offer("SYNRA://DEVICE/?id=$id")
        assertSame(first, links.screen.value)
        links.offer(deviceLink(other))
        assertFalse(links.dismiss(first))
        assertEquals(other, links.screen.value?.id)
        assertTrue(links.dismiss(links.screen.value!!))
        links.offer(link)
        assertFalse(links.dismiss(first))
        assertEquals(id, links.screen.value?.id)
    }
}
