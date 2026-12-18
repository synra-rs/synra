package com.synra.app

import android.os.Bundle
import android.os.SystemClock
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.*
import java.util.UUID
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Drive the actual Compose controls on the test application, never a user's profile. */
@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class AuditTest {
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
        val panel = host.openPanel(key)
        try {
            repeat(15) { panel.refresh() }
        } finally {
            panel.dismiss()
            panel.close()
        }
        assertTrue(host.pluginAudit(key, 0u).more)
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

    private fun node(label: String): AccessibilityNodeInfo {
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

    private fun button(label: String): AccessibilityNodeInfo {
        var item = node(label)
        while (!item.isClickable) item = checkNotNull(item.parent) { "No button: $label" }
        return item
    }

    private fun click(label: String) {
        val item = button(label)
        check(item.isEnabled && item.performAction(AccessibilityNodeInfo.ACTION_CLICK)) { "Cannot click: $label" }
    }

    private fun input(text: String) {
        val options = Bundle().apply {
            putCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, text)
        }
        check(node("").performAction(AccessibilityNodeInfo.ACTION_SET_TEXT, options))
    }

    @Test(timeout = 240000)
    fun clearRequiresConfirmationAndRetentionTracksTheProfile() {
        val included = runner.context.assets.list("")?.contains("hotkey.synra") == true
        if (InstrumentationRegistry.getArguments().getString("requireHotkey") == "true") {
            assertTrue("Run scripts/android-fixture.ps1 and rebuild androidTest", included)
        }
        assumeTrue(included)
        val dir = app.cacheDir.resolve("audit-" + UUID.randomUUID())
        val host = runBlocking { app.host(dir) }
        try {
            val key = runBlocking { prepare(host) }
            ActivityScenario.launch(MainActivity::class.java).use { activity ->
                click("插件")
                click("额度与审计")
                node("运行额度")
                click("下一页")
                node("第 2 页")
                click("刷新")
                node("第 1 页")
                click("清空记录")
                node("确认清空")
                activity.recreate()
                node("运行额度")
                assertTrue(host.pluginAudit(key, 0u).more)
                click("清空记录")
                click("取消")
                assertTrue(host.pluginAudit(key, 0u).more)
                click("清空记录")
                click("确认清空")
                node("暂无审计记录")
                assertTrue(host.pluginAudit(key, 0u).items.isEmpty())
                click("返回插件")
                retention(host, key)
            }
        } finally {
            runBlocking { app.releaseHost() }
            dir.deleteRecursively()
        }
    }

    private fun retention(host: MobileHost, key: ExtensionKey) {
        click("审计保留期 · 14 天")
        input("7")
        node("保存将永久删除超过新保留期的审计记录。")
        input("12345678901234567890")
        node("12345")
        assertFalse(button("保存").isEnabled)
        input("7")
        node("保存将永久删除超过新保留期的审计记录。")
        host.setAuditRetention(key.epoch, 14u, 21u)
        node("保留期已变化，请重新核对。")
        click("取消")
        click("继续编辑")
        click("载入当前设置")
        node("当前保留 21 天")
        input("9")
        node("保存将永久删除超过新保留期的审计记录。")
        click("取消")
        click("放弃修改")
        assertEquals(21u, host.library().auditDays)
        click("审计保留期 · 21 天")
        input("7")
        node("保存将永久删除超过新保留期的审计记录。")
        click("保存")
        node("审计保留期 · 7 天")
        assertEquals(7u, host.library().auditDays)
    }
}
