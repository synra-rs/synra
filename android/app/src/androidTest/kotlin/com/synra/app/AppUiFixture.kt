package com.synra.app

import android.os.Bundle
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.*
import java.util.UUID
import kotlinx.coroutines.runBlocking

/** Drive the actual Compose controls on the test application, never a user's profile. */
@androidx.annotation.RequiresApi(33)
abstract class AppUiFixture {
    protected val runner = InstrumentationRegistry.getInstrumentation()
    private val app = runner.targetContext.applicationContext as SynraApplication
    private val ui get() = runner.uiAutomation

    private fun find(node: AccessibilityNodeInfo, label: String): AccessibilityNodeInfo? {
        if (label.isEmpty() && node.isEditable || label.isNotEmpty() &&
            (node.text?.toString() == label || node.contentDescription?.toString() == label)) {
            return node
        }
        repeat(node.childCount) { index ->
            node.getChild(index)?.let { child -> find(child, label)?.let { return it } }
        }
        return null
    }

    protected fun node(label: String, timeoutMs: Long = 12000): AccessibilityNodeInfo {
        val deadline = SystemClock.uptimeMillis() + timeoutMs
        while (SystemClock.uptimeMillis() < deadline) {
            ui.clearCache()
            val root = ui.rootInActiveWindow
            if (root?.packageName?.toString() == app.packageName) {
                find(root, label)?.let { return it }
            }
            SystemClock.sleep(if (timeoutMs > 12000) 350 else 80)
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

    protected fun withHost(test: (MobileHost) -> Unit) {
        val dir = app.cacheDir.resolve("ui-" + UUID.randomUUID())
        val host = runBlocking { app.host(dir) }
        val result = runCatching { test(host) }
        val cleanup = runCatching {
            runBlocking { app.releaseHost() }
            dir.deleteRecursively()
        }
        // A shutdown error must not obscure which UI assertion failed first.
        result.exceptionOrNull()?.let { error ->
            cleanup.exceptionOrNull()?.let(error::addSuppressed)
            throw error
        }
        cleanup.getOrThrow()
    }
}
