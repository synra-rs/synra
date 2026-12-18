package com.synra.app

import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue

@androidx.annotation.RequiresApi(33)
abstract class PluginUiFixture : AppUiFixture() {
    private suspend fun MobileHost.awaitCatalog(matches: (PluginCatalog) -> Boolean) = withTimeout(15000) {
        var current = library()
        while (!matches(current)) {
            delay(25)
            current = library()
        }
        current
    }

    private suspend fun prepare(host: MobileHost): ExtensionKey {
        val token = host.beginPackage()
        runner.context.assets.open("hotkey.synra").use { host.readPackage(token, it) }
        host.reviewPackage(token)
        val review = host.awaitCatalog { it.review != null }.review!!
        assertNotNull(review.fingerprint)
        host.decideInstall(review.token, true)
        val installed = host.awaitCatalog { it.installed.isNotEmpty() }.installed.single()
        val grants = installed.permissions.filter { it.available }.map { it.name }
        host.manage(installed.key, ExtensionAction.Consent(grants))
        val approved = host.awaitCatalog { it.installed.single().approved }.installed.single()
        host.manage(approved.key, ExtensionAction.Enable)
        val key = host.awaitCatalog { it.installed.single().active }.installed.single().key
        return key
    }

    protected fun withPlugin(
        test: (MobileHost, ExtensionKey, ActivityScenario<MainActivity>) -> Unit,
    ) {
        val included = runner.context.assets.list("")?.contains("hotkey.synra") == true
        if (InstrumentationRegistry.getArguments().getString("requireHotkey") == "true") {
            assertTrue("Run scripts/android-fixture.ps1 and rebuild androidTest", included)
        }
        assumeTrue(included)
        withHost { host ->
            val key = runBlocking { prepare(host) }
            ActivityScenario.launch(MainActivity::class.java).use { activity ->
                click("插件")
                test(host, key, activity)
            }
        }
    }
}
