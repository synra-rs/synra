package com.synra.app

import android.content.ClipData
import android.content.Intent
import android.net.Uri
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class ExternalPackageTest : AppUiFixture() {
    private fun view(uri: String) = Intent(Intent.ACTION_VIEW)
        .setDataAndType(Uri.parse(uri), "application/x-synra")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)

    @Test
    fun queueRejectsAmbiguousPayloadsAndStaleDismissals() {
        val queue = ExternalPackages()
        val uri = "content://com.example.packages/1"
        val rejected = listOf(
            view("file:///tmp/package.synra"),
            view("content:///empty"),
            view("content://me@com.example/test"),
            view(uri).setFlags(0),
            view(uri).setDataAndType(Uri.parse(uri), "text/plain"),
            view(uri).apply { clipData = ClipData.newRawUri("other", Uri.parse(uri + "2")) },
            Intent(Intent.ACTION_SEND).setType("application/x-synra").putExtra(Intent.EXTRA_STREAM, "text")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
        )
        for (bad in rejected) {
            queue.receive(bad)
            assertTrue(queue.screen.value.entries.isEmpty())
            assertNotNull(queue.screen.value.problem)
            queue.ignore(queue.screen.value)
        }
        queue.receive(view(uri).addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY))
        assertTrue(queue.screen.value.entries.isEmpty())
        queue.receive(view(uri))
        val old = queue.screen.value
        queue.receive(view(uri))
        assertSame(old, queue.screen.value)
        queue.receive(view(uri + "2"))
        queue.ignore(old)
        assertEquals(2, queue.screen.value.entries.size)
        queue.remove(old.entries.single())
        queue.remove(old.entries.single())
        assertEquals(uri + "2", queue.screen.value.entries.single().uri.toString())
        val many = Intent(Intent.ACTION_SEND_MULTIPLE).setType("application/x-synra")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            .putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList((1..8).map { Uri.parse("$uri/$it") }))
        queue.receive(many)
        assertEquals(1, queue.screen.value.entries.size)
        assertNotNull(queue.screen.value.problem)
        queue.ignore(queue.screen.value)
        queue.receive(many)
        assertEquals(8, queue.screen.value.entries.size)
    }

    private fun send(activity: ActivityScenario<MainActivity>, kind: String) {
        lateinit var model: PluginViewModel
        activity.onActivity {
            model = ViewModelProvider(it)[PluginViewModel::class.java]
            it.startActivity(
                Intent().setClassName(runner.context.packageName, "com.synra.app.test.PackageSource\$Share")
                    .putExtra("kind", kind),
            )
        }
        runBlocking {
            withTimeout(20000) { model.external.screen.first { it.entries.isNotEmpty() || it.problem != null } }
        }
    }

    private fun reads(file: String = "hotkey.synra"): Int {
        val uri = Uri.parse("content://${runner.context.packageName}.samples/$file")
        return checkNotNull(runner.targetContext.contentResolver.query(uri, null, null, null, null)).use {
            check(it.moveToFirst())
            it.getInt(0)
        }
    }

    @Test(timeout = 90000)
    fun launchWithoutAReadGrantShowsOneDismissibleError() = withHost { host ->
        val bad = view("content://com.example.packages/bad").setFlags(0)
            .setClass(runner.targetContext, MainActivity::class.java)
        ActivityScenario.launch<MainActivity>(bad).use { activity ->
            click("插件 · 导入提示")
            click("知道了")
            activity.recreate()
            click("设备")
            node("插件")
            assertNull(host.library().review)
        }
    }

    @Test(timeout = 90000)
    fun cancelledStreamLeavesTheSlotReadyForAnotherPackage() = withHost { host ->
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            node("插件")
            send(activity, "slow")
            click("插件 · 待导入")
            val before = reads("slow.synra")
            click("读取并审核")
            runBlocking {
                withTimeout(5000) {
                    while (reads("slow.synra") == before) delay(50)
                }
            }
            click("取消读取")
            node("已取消读取")
            assertNull(host.library().review)
            host.cancelPackage(host.beginPackage())
        }
    }

    @Test(timeout = 240000)
    fun externalGrantIsReadOnlyAfterExplicitChoice() {
        val included = runner.context.assets.list("")?.contains("hotkey.synra") == true
        if (InstrumentationRegistry.getArguments().getString("requireHotkey") == "true") assertTrue(included)
        assumeTrue(included)
        withHost { host ->
            ActivityScenario.launch(MainActivity::class.java).use { activity ->
                click("设置")
                click("本机设置")
                input("未保存名称")
                node("15 / 64 字节")
                send(activity, "multiple")
                node("未保存名称")
                click("取消")
                click("放弃修改")
                click("插件 · 待导入")
                node("外部插件包 · 待导入 2 个")
                val before = reads()
                activity.recreate()
                node("外部插件包 · 待导入 2 个")
                assertEquals(before, reads())
                assertNull(host.library().review)
                click("读取并审核")
                node("插件包校验失败。更新前请先停用已安装的版本。", timeoutMs = 30000)
                node("外部插件包 · 待导入 1 个")
                assertEquals(before + 1, reads())
                click("读取并审核")
                node("审核插件包", timeoutMs = 90000)
                val review = host.library().review!!
                assertNotNull(review.fingerprint)
                assertTrue(host.library().installed.isEmpty())
                assertEquals(before + 2, reads())
                send(activity, "view")
                node("审核插件包")
                assertEquals(review.token, host.library().review?.token)
                click("放弃")
                node("外部插件包 · 待导入 1 个")
                click("忽略")
                click("设备")
                node("插件")
                send(activity, "single")
                click("插件 · 待导入")
                click("忽略")
                assertEquals(before + 2, reads())
                assertTrue(host.library().installed.isEmpty())
            }
        }
    }
}
