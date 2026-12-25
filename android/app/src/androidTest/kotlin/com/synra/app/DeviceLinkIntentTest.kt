package com.synra.app

import android.content.ClipData
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.setContent
import androidx.lifecycle.ViewModelProvider
import com.synra.app.bindings.Device
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class DeviceLinkIntentTest : AppUiFixture() {
    private val peer = "abcdef01-2345-4678-9abc-123456789abc"

    private fun view(id: String) = Intent(Intent.ACTION_VIEW, Uri.parse(deviceLink(id)))
        .addCategory(Intent.CATEGORY_BROWSABLE)
        .setPackage(runner.targetContext.packageName)

    @Test
    fun mixedPayloadsCannotBecomeDeviceOrPackageActions() {
        val links = DeviceLinks()
        val file = Uri.parse("content://com.example.files/1")
        assertFalse(links.receive(Intent(Intent.ACTION_VIEW, file)))
        assertTrue(links.receive(view(peer).addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY)))
        assertNull(links.screen.value)
        for (intent in listOf(
            view(peer).putExtra(Intent.EXTRA_STREAM, file),
            view(peer).putExtra(Intent.EXTRA_TEXT, "unexpected"),
            view(peer).apply { clipData = ClipData.newRawUri("other", file) },
            view(peer).setDataAndType(Uri.parse(deviceLink(peer)), "application/x-synra"),
        )) {
            assertTrue(links.receive(intent))
            val pending = links.screen.value!!
            assertNull(pending.id)
            links.dismiss(pending)
        }
    }

    @Test(timeout = 90000)
    fun deviceLinkSurvivesRecreationAndWaitsForAnExplicitScan() = withHost { host ->
        val intent = view(peer).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        assertEquals(MainActivity::class.java.name, intent.resolveActivity(runner.targetContext.packageManager)?.className)
        ActivityScenario.launch<MainActivity>(intent).use { activity ->
            node("查看链接")
            activity.recreate()
            click("查看链接")
            node(peer)
            node("扫描查找")
            assertNull(host.snapshot().scanRequest)
            assertNull(host.snapshot().pairing)
            click("扫描查找")
            node("取消扫描")
            click("取消扫描")
            node("扫描设备")
            click("忽略")
            assertNull(host.snapshot().pairing)
        }
    }

    @Test(timeout = 90000)
    fun openingTheMatchedRowDoesNotStartPairing() = withHost { host ->
        val target = Device(peer, "工作室", "desktop", true, DeviceGroup.NEARBY, false)
        val home = host.snapshot().copy(devices = listOf(target))
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                val provider = ViewModelProvider(owner)
                val model = provider[HomeViewModel::class.java]
                val plugins = provider[PluginViewModel::class.java]
                val requests = provider[RequestsViewModel::class.java]
                assertTrue(model.links.receive(view(peer)))
                owner.setContent {
                    SynraScreen(ScreenState(home = home), true, plugins, requests, model) {}
                }
            }
            click("查看链接")
            node(peer)
            click("查看设备")
            node("工作室")
            node("配对")
            assertEquals(peer, node("").text?.toString())
            assertNull(host.snapshot().pairing)
            assertNull(host.snapshot().scanRequest)
        }
    }

    @Test(timeout = 90000)
    fun aWarmLinkWaitsForTheNameDraftAndCannotPairWithSelf() = withHost { host ->
        val own = host.snapshot().localId
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            click("设置")
            click("本机设置")
            node("复制设备链接")
            input("草稿保留")
            lateinit var links: DeviceLinks
            activity.onActivity {
                links = ViewModelProvider(it)[HomeViewModel::class.java].links
                it.startActivity(view(own))
            }
            runBlocking { withTimeout(10000) { links.screen.first { it?.id == own } } }
            node("草稿保留")
            click("取消")
            click("放弃修改")
            click("查看链接")
            node("这是本机的设备链接。")
            click("忽略")
            assertNull(host.snapshot().scanRequest)
            assertNull(host.snapshot().pairing)
            assertNotEquals("草稿保留", host.snapshot().localName)
        }
    }
}
