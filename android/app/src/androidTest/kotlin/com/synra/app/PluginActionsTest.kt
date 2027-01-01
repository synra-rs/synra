package com.synra.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class PluginActionsTest : PluginUiFixture() {
    @Test(timeout = 150000)
    fun favoriteAndCancelDisable() {
        withPlugin { host, _, _ ->
            val plugin = host.library().installed.single()
            fun star(pinned: Boolean) =
                (if (pinned) "取消首页收藏" else "收藏到首页") + " · " + plugin.title
            val pinned = plugin.homePosition != null
            click(star(pinned))
            node(star(!pinned))
            assertEquals(!pinned, host.library().installed.single().homePosition != null)
            click("更多操作 · ${plugin.title}")
            click("停用")
            node("确认停用？")
            click("取消")
            node("打开")
            assertTrue(host.library().installed.single().active)
        }
    }
}
