package com.synra.app

import android.content.ClipData
import android.content.Intent
import android.net.Uri
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class DeviceLinkIntentTest {
    private val runner = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation()
    private val ui get() = runner.uiAutomation
    private val peer = "abcdef01-2345-4678-9abc-123456789abc"

    private fun view(id: String) = Intent(Intent.ACTION_VIEW, Uri.parse(deviceLink(id)))
        .addCategory(Intent.CATEGORY_BROWSABLE)
        .setPackage(runner.targetContext.packageName)

    @Test
    fun systemRoutesOnlySupportedSynraLinkHosts() {
        val packages = runner.targetContext.packageManager
        fun resolve(raw: String) = view(peer).setData(Uri.parse(raw)).resolveActivity(packages)
        assertEquals(MainActivity::class.java.name, resolve("synra://share?text=test")?.className)
        assertNull(resolve("synra://unknown?text=test"))
        assertNull(resolve("https://share?text=test"))
    }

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

    @Test
    fun deviceLinkSurvivesRecreationAndWaitsForAnExplicitScan() {
        val intent = view(peer).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        assertEquals(MainActivity::class.java.name, intent.resolveActivity(runner.targetContext.packageManager)?.className)
        ActivityScenario.launch<MainActivity>(intent).use { activity ->
            DevicePageTest.await(ui, "扫描查找")
            activity.recreate()
            DevicePageTest.tap(ui, "扫描查找")
            DevicePageTest.await(ui, "扫描中")
            DevicePageTest.tap(ui, "忽略")
            DevicePageTest.tap(ui, "=设备")
            DevicePageTest.await(ui, "扫描设备")
        }
    }

    @Test
    fun sharedTextRequiresExplicitPreviewAndBackOnlyHidesThePreview() {
        val intent = Intent(Intent.ACTION_SEND).setType("text/plain")
            .putExtra(Intent.EXTRA_TEXT, "https://example.test/review")
            .setPackage(runner.targetContext.packageName).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        ActivityScenario.launch<MainActivity>(intent).use {
            DevicePageTest.tap(ui, "=查看")
            DevicePageTest.await(ui, "复制全文")
            runner.sendKeyDownUpSync(android.view.KeyEvent.KEYCODE_BACK)
            DevicePageTest.await(ui, "=查看")
            DevicePageTest.tap(ui, "=忽略")
        }
    }
}
