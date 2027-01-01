package com.synra.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.*
import java.util.UUID
import kotlinx.coroutines.*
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

    private suspend fun exitPanel(host: MobileHost, key: ExtensionKey) = coroutineScope {
        val panel = host.openPanel(key)
        try {
            val token = panel.tree().token
            panel.hide()
            assertNotEquals(token, panel.refresh().token)
            val observer = async(start = CoroutineStart.UNDISPATCHED) { panel.changed() }
            panel.dismiss()
            withTimeout(5000) { observer.await() }
        } finally {
            panel.close()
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
        val host = startIsolatedHost(dir.absolutePath)
        try {
            runBlocking {
                host.awaitLibrary { it.ready }
                val bad = host.beginPackage()
                host.appendPackage(bad, byteArrayOf(1))
                assertThrows(MobileException.Package::class.java) { host.reviewPackage(bad) }

                val token = host.beginPackage()
                assets.open("hotkey.synra").use { it.forEachChunk { chunk -> host.appendPackage(token, chunk) } }
                host.reviewPackage(token)
                val review = host.awaitLibrary { it.review != null }.review!!
                assertEquals("@synra-plugin/hotkey", review.id)
                assertFalse(review.fingerprint.isNullOrBlank())
                host.decideInstall(review.token, true)
                assertThrows(MobileException.Stale::class.java) { host.decideInstall(review.token, true) }

                val installed = host.awaitLibrary { it.installed.isNotEmpty() }.installed.single()
                assertTrue(installed.enabled && installed.approved && installed.active)
                assertTrue(installed.permissions.all { it.available == it.granted })
                assertEquals(review.fingerprint, installed.fingerprint)
                assertThrows(MobileException.Unavailable::class.java) {
                    host.manage(installed.key, ExtensionAction.Enable)
                }
                val grants = installed.permissions.filter { it.available }.map { it.name }
                assertFalse("platform:simulate-keys" in grants)
                val active = installed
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
