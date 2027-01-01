package com.synra.app

import android.content.ClipData
import android.content.Intent
import android.net.Uri
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.ExtensionAction
import com.synra.app.bindings.PluginCatalog
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class ExternalPackageTest {
    private val runner = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation()
    private val ui get() = runner.uiAutomation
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

    private fun send(activity: ActivityScenario<MainActivity>) {
        activity.onActivity {
            it.startActivity(
                Intent().setClassName(runner.context.packageName, "com.synra.app.test.PackageSource\$Share")
                    .putExtra("kind", "single"),
            )
        }
        DevicePageTest.await(ui, "外部插件包")
    }

    private fun reads(file: String = "hotkey.synra"): Int {
        val uri = Uri.parse("content://${runner.context.packageName}.samples/$file")
        return checkNotNull(runner.targetContext.contentResolver.query(uri, null, null, null, null)).use {
            check(it.moveToFirst())
            it.getInt(0)
        }
    }

    @Test
    fun launchWithoutAReadGrantShowsOneDismissibleError() {
        ActivityScenario.launch(MainActivity::class.java).use { screen ->
            screen.onActivity { Intents.receive(it, view("content://org.example/untrusted").setFlags(0)) }
            DevicePageTest.await(ui, "无法打开外部请求")
            DevicePageTest.tap(ui, "忽略")
        }
    }

    @Test(timeout = 120000)
    fun externalGrantIsReadOnlyAfterExplicitChoice() {
        val included = runner.context.assets.list("")?.contains("hotkey.synra") == true
        if (InstrumentationRegistry.getArguments().getString("requireHotkey") == "true") assertTrue(included)
        assumeTrue(included)
        ActivityScenario.launch(MainActivity::class.java).use { screen ->
            send(screen)
            val before = reads()
            screen.recreate()
            DevicePageTest.tap(ui, "忽略")
            send(screen)
            assertEquals(before, reads())
            DevicePageTest.tap(ui, "=审核")
            DevicePageTest.await(ui, "安装并启用")
            val app = runner.targetContext.applicationContext as SynraApplication
            val host = runBlocking { app.host() }
            val id = "@synra-plugin/hotkey"
            fun awaitCatalog(ready: (PluginCatalog) -> Boolean) = runBlocking {
                withTimeout(15000) {
                    var catalog = host.library()
                    while (!ready(catalog)) {
                        delay(50)
                        catalog = host.library()
                    }
                    catalog
                }
            }
            fun PluginCatalog.hotkey() = installed.singleOrNull { it.key.id == id }
            val initial = host.library()
            assertEquals(id, initial.review?.id)
            assertNull(initial.hotkey())
            assertEquals(before + 1, reads())
            DevicePageTest.tap(ui, "=安装并启用")
            val first = awaitCatalog { it.hotkey()?.active == true }.hotkey()!!
            try {
                send(screen)
                DevicePageTest.tap(ui, "=审核")
                DevicePageTest.await(ui, "=覆盖安装")
                val pending = host.library()
                assertEquals(first.version, pending.review?.previous)
                assertEquals(first.key, pending.hotkey()?.key)
                DevicePageTest.tap(ui, "=覆盖安装")
                awaitCatalog { it.review == null && it.hotkey()?.active == true && it.hotkey()?.key != first.key }
            } finally {
                host.library().hotkey()?.let { plugin ->
                    if (plugin.enabled) host.manage(plugin.key, ExtensionAction.Disable)
                    val stopped = awaitCatalog { it.hotkey()?.enabled == false }.hotkey()!!
                    host.manage(stopped.key, ExtensionAction.Remove)
                    awaitCatalog { it.hotkey() == null }
                }
            }
        }
    }
}
