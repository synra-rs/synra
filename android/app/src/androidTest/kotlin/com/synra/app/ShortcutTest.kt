package com.synra.app

import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.*
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class ShortcutTest : AppUiFixture() {
    private suspend fun MobileHost.awaitCatalog(matches: (PluginCatalog) -> Boolean) = withTimeout(20000) {
        var catalog = library()
        while (!matches(catalog)) {
            delay(50)
            catalog = library()
        }
        catalog
    }

    @Test(timeout = 120000)
    fun editHomeAndReturnFromPluginPage() {
        val included = runner.context.assets.list("")?.contains("synra.synra") == true
        if (InstrumentationRegistry.getArguments().getString("requireSynra") == "true") {
            assertTrue("Run scripts/android-fixture.ps1 -SynraPackage and rebuild androidTest", included)
        }
        assumeTrue(included)
        withHost { host ->
            val plugin = runBlocking {
                val token = host.beginPackage()
                runner.context.assets.open("synra.synra").use { host.readPackage(token, it) }
                host.reviewPackage(token)
                val review = host.awaitCatalog { it.review != null }.review!!
                host.decideInstall(review.token, true)
                host.awaitCatalog { it.installed.singleOrNull()?.active == true }.installed.single()
            }
            val home = checkNotNull(plugin.homeAction).title
            val toolbar = checkNotNull(plugin.toolbarAction).title
            ActivityScenario.launch(MainActivity::class.java).use { activity ->
                node(home)
                click("编辑")
                click("取消首页收藏 · ${plugin.title}")
                node("收藏到首页 · ${plugin.title}")
                click("完成")
                activity.recreate()
                click("添加")
                node("完成")
                click("收藏到首页 · ${plugin.title}")
                node("取消首页收藏 · ${plugin.title}")
                click("完成")
                node("编辑")
                click(home)
                click(toolbar)
                node("刷新")
                runner.uiAutomation.performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
                node("请先在「设备」中配对电脑")
                node(toolbar)
                runner.uiAutomation.performGlobalAction(android.accessibilityservice.AccessibilityService.GLOBAL_ACTION_BACK)
                node("快捷操作")
                node(home)
            }
        }
    }
}
