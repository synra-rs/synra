package com.synra.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import com.synra.app.bindings.*
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class AuditTest : PluginUiFixture() {
    private suspend fun recordCalls(host: MobileHost, key: ExtensionKey) {
        val panel = host.openPanel(key)
        try {
            repeat(15) { panel.refresh() }
        } finally {
            panel.dismiss()
            panel.close()
        }
        assertTrue(host.pluginAudit(key, 0u).more)
    }

    @Test(timeout = 240000)
    fun clearRequiresConfirmationAndRetentionTracksTheProfile() {
        withPlugin { host, key, activity ->
            runBlocking { recordCalls(host, key) }
            click("更多操作 · ${host.library().installed.single().title}")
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
    }

    private fun retention(host: MobileHost, key: ExtensionKey) {
        click("插件库设置")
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
        click("插件库设置")
        click("审计保留期 · 21 天")
        input("7")
        node("保存将永久删除超过新保留期的审计记录。")
        click("保存")
        click("插件库设置")
        node("审计保留期 · 7 天")
        assertEquals(7u, host.library().auditDays)
    }
}
