package com.synra.app

import com.synra.app.bindings.Extension
import com.synra.app.bindings.ExtensionControls
import com.synra.app.bindings.ExtensionStatus
import com.synra.app.bindings.ExtensionKey
import com.synra.app.bindings.Permission
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SharedFilesTest {
    private val send = Permission("file:transfer:send", "", null, false, true, true)
    private val plugin = Extension(
        key = ExtensionKey("session", "@test/files", 1L),
        title = "Files", version = "1.0.0", publisher = "test", fingerprint = null,
        approved = true, enabled = true, active = true, hasView = true,
        homeAction = null, toolbarAction = null, homePosition = null,
        sharesFiles = true, status = ExtensionStatus.RUNNING,
        controls = ExtensionControls(true, true, false, true, false, false),
        missingComponent = null, permissions = listOf(send),
    )

    @Test
    fun explicitHandlerStillNeedsAnActiveViewAndTheSendGrant() {
        assertTrue(plugin.handlesFiles())
        assertFalse(plugin.copy(hasView = false).handlesFiles())
        assertFalse(plugin.copy(active = false).handlesFiles())
        assertFalse(plugin.copy(permissions = listOf(send.copy(granted = false))).handlesFiles())
    }

    @Test
    fun unrelatedPermissionsCannotRegisterAHandler() {
        val oldCombination = listOf(send, send.copy(name = "platform:read-clipboard"),
            send.copy(name = "file:transfer:selection"))
        assertFalse(plugin.copy(sharesFiles = false, permissions = oldCombination).handlesFiles())
    }
}
