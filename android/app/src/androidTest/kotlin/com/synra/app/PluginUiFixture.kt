package com.synra.app

import android.os.Bundle
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.*
import java.util.UUID
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue

/** Drive the actual Compose controls on the test application, never a user's profile. */
@androidx.annotation.RequiresApi(33)
abstract class PluginUiFixture {
    private val runner = InstrumentationRegistry.getInstrumentation()
    private val app = runner.targetContext.applicationContext as SynraApplication
    private val ui get() = runner.uiAutomation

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

    private fun find(node: AccessibilityNodeInfo, label: String): AccessibilityNodeInfo? {
        if (label.isEmpty() && node.isEditable || node.text?.toString() == label && label.isNotEmpty()) {
            return node
        }
        repeat(node.childCount) { index ->
            node.getChild(index)?.let { child -> find(child, label)?.let { return it } }
        }
        return null
    }

    protected fun node(label: String): AccessibilityNodeInfo {
        val deadline = SystemClock.uptimeMillis() + 12000
        while (SystemClock.uptimeMillis() < deadline) {
            ui.clearCache()
            val root = ui.rootInActiveWindow
            if (root?.packageName?.toString() == app.packageName) {
                find(root, label)?.let { return it }
            }
            SystemClock.sleep(80)
        }
        error("Missing Synra control: $label")
    }

    protected fun button(label: String): AccessibilityNodeInfo {
        var item = node(label)
        while (!item.isClickable) item = checkNotNull(item.parent) { "No button: $label" }
        return item
    }

    protected fun click(label: String) {
        val item = button(label)
        check(item.isEnabled && item.performAction(AccessibilityNodeInfo.ACTION_CLICK)) { "Cannot click: $label" }
    }

    protected fun input(text: String) {
        val options = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        }
        check(node("").performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, options))
    }

    protected fun withPlugin(
        test: (MobileHost, ExtensionKey, ActivityScenario<MainActivity>) -> Unit,
    ) {
        val included = runner.context.assets.list("")?.contains("hotkey.synra") == true
        if (InstrumentationRegistry.getArguments().getString("requireHotkey") == "true") {
            assertTrue("Run scripts/android-fixture.ps1 and rebuild androidTest", included)
        }
        assumeTrue(included)
        val dir = app.cacheDir.resolve("plugin-ui-" + UUID.randomUUID())
        val host = runBlocking { app.host(dir) }
        try {
            val key = runBlocking { prepare(host) }
            ActivityScenario.launch(MainActivity::class.java).use { activity ->
                click("插件")
                test(host, key, activity)
            }
        } finally {
            runBlocking { app.releaseHost() }
            dir.deleteRecursively()
        }
    }
}
