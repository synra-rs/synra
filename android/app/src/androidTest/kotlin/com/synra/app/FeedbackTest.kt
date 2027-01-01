package com.synra.app

import android.graphics.Rect
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class FeedbackTest : AppUiFixture() {
    @Test(timeout = 60000)
    fun aLongFailureCanBeReadWithoutMovingThePage() = withHost { host ->
        val home = host.snapshot()
        val message = "操作失败".repeat(30)
        val state = mutableStateOf(PluginState())
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                val requests = ViewModelProvider(owner)[RequestsViewModel::class.java]
                owner.setContent {
                    Column(Modifier.fillMaxSize()) {
                        Spacer(Modifier.weight(1f))
                        Text("页面末尾")
                        FeedbackHost(Page.Plugins, home, ScreenState(home = home), state.value, requests)
                    }
                }
            }
            fun bounds() = Rect().also { node("页面末尾").getBoundsInScreen(it) }
            val before = bounds()
            activity.onActivity { state.value = PluginState(error = message) }
            node(message)
            assertEquals(before, bounds())
            click(message)
            node("消息与任务")
            node(message)
            activity.onActivity { state.value = PluginState() }
            assertEquals(before, bounds())
        }
    }
}
