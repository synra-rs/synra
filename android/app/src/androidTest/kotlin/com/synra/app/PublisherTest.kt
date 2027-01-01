package com.synra.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import com.synra.app.bindings.*
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class PublisherTest : PluginUiFixture() {
    @Test(timeout = 240000)
    fun changesRequireCurrentConfirmationAndOutliveThePlugin() {
        withPlugin { host, key, activity ->
            val fingerprint = host.library().installed.single().fingerprint!!
            click("插件库设置")
            click("发布者密钥")
            node("尚未决定")
            node("签名指纹  $fingerprint")
            click("信任密钥")
            node("确认信任密钥")
            host.setAuditRetention(key.epoch, 14u, 30u)
            node("记录已变化，请取消后重新核对。")
            click("取消")
            node("尚未决定")
            assertEquals(PublisherTrust.SEEN, host.library().publishers.single().trust)
            click("信任密钥")
            click("确认信任密钥")
            node("已信任")
            assertTrue(host.library().installed.single().active)
            click("吊销密钥")
            node("确认吊销密钥")
            activity.recreate()
            node("已信任")
            click("吊销密钥")
            click("取消")
            node("已信任")
            assertTrue(host.library().installed.single().active)
            click("吊销密钥")
            click("确认吊销密钥")
            node("已吊销")
            val stopped = host.library().installed.single()
            assertFalse(stopped.enabled || stopped.active)
            click("返回插件")
            node("签名密钥已吊销，无法启用。")
            click("插件库设置")
            click("发布者密钥")
            node("已吊销")
            host.manage(stopped.key, ExtensionAction.Remove)
            node("没有使用此指纹的已安装插件")
            click("重置信任")
            click("确认重置信任")
            node("尚未决定")
            val saved = host.library()
            assertTrue(saved.installed.isEmpty())
            assertEquals(fingerprint, saved.publishers.single().fingerprint)
            assertEquals(PublisherTrust.SEEN, saved.publishers.single().trust)
        }
    }
}
