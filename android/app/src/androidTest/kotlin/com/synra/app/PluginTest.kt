package com.synra.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.*
import java.util.UUID
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class PluginTest {
    private val runner = InstrumentationRegistry.getInstrumentation()

    private suspend fun MobileHost.awaitLibrary(ready: (PluginCatalog) -> Boolean): PluginCatalog =
        withTimeout(10000) {
            var current = library()
            while (!ready(current)) {
                delay(20)
                current = library()
            }
            current
        }

    /** Reproduce Android Back with a suspended observer and Main.immediate as in viewModelScope. */
    private suspend fun exitPanel(host: MobileHost, key: ExtensionKey) {
        withContext(Dispatchers.Main.immediate) {
            val state = MutableStateFlow(PluginState())
            val session = PanelSession(this, key, state) { error("Unexpected closure: $it") }
            try {
                session.open { host.openPanel(key) }
                withTimeout(5000) { state.first { it.tree != null } }
                yield()
                session.hide()
                session.resume()
                withTimeout(5000) { state.first { it.tree != null } }
                yield()
            } finally {
                session.dispose()
            }
        }
    }

    @Test(timeout = 90000)
    fun signedController() {
        val assets = runner.context.assets
        val included = assets.list("")?.contains("hotkey.synra") == true
        if (InstrumentationRegistry.getArguments().getString("requireHotkey") == "true") {
            assertTrue("Run scripts/android-fixture.ps1 and rebuild androidTest", included)
        }
        assumeTrue(included)
        val dir = runner.targetContext.cacheDir.resolve("plugin-" + UUID.randomUUID())
        val host = startMobileHost(dir.absolutePath)
        try {
            runBlocking {
                host.awaitLibrary { it.ready }
                val bad = host.beginPackage()
                host.appendPackage(bad, byteArrayOf(1))
                assertThrows(MobileException.Package::class.java) { host.reviewPackage(bad) }

                val token = host.beginPackage()
                assets.open("hotkey.synra").use { host.readPackage(token, it) }
                host.reviewPackage(token)
                val review = host.awaitLibrary { it.review != null }.review!!
                assertEquals("@synra-plugin/hotkey", review.id)
                assertFalse(review.fingerprint.isNullOrBlank())
                host.decideInstall(review.token, true)
                assertThrows(MobileException.Stale::class.java) { host.decideInstall(review.token, true) }

                val installed = host.awaitLibrary { it.installed.isNotEmpty() }.installed.single()
                assertFalse(installed.enabled || installed.approved || installed.active)
                assertEquals(review.fingerprint, installed.fingerprint)
                assertThrows(MobileException.Unavailable::class.java) {
                    host.manage(installed.key, ExtensionAction.Enable)
                }
                val grants = installed.permissions.filter { it.available }.map { it.name }
                assertFalse("platform:simulate-keys" in grants)
                host.manage(installed.key, ExtensionAction.Consent(grants))
                val approved = host.awaitLibrary { it.installed.single().approved }.installed.single()
                host.manage(approved.key, ExtensionAction.Enable)
                val active = host.awaitLibrary { it.installed.single().active }.installed.single()
                exitPanel(host, active.key)
                val panel = host.openPanel(active.key)
                try {
                    val first = panel.tree()
                    assertTrue(first.nodes.any {
                        val kind = it.kind
                        kind is ControlKind.Text && kind.value.contains("没有已配对的电脑") ||
                            kind is ControlKind.Status && kind.value.contains("没有已配对的电脑")
                    })
                    panel.hide()
                    assertThrows(MobileException.Stale::class.java) { panel.tree() }
                    assertNotEquals(first.token, panel.refresh().token)
                    host.manage(active.key, ExtensionAction.Revoke)
                    assertFalse(withTimeout(5000) { panel.changed() })
                    assertThrows(MobileException.Stale::class.java) { panel.tree() }
                } finally {
                    panel.dismiss()
                    panel.close()
                }
                val revoked = host.awaitLibrary { !it.installed.single().approved }.installed.single()
                host.manage(revoked.key, ExtensionAction.Remove)
                host.awaitLibrary { it.installed.isEmpty() }
            }
        } finally {
            host.shutdown()
            host.close()
            dir.deleteRecursively()
        }
    }
}
