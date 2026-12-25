package com.synra.app

import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Surface
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import com.synra.app.bindings.Control
import com.synra.app.bindings.ControlKind
import com.synra.app.bindings.ControlStyle
import com.synra.app.bindings.PanelTree
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class PluginRowsTest : AppUiFixture() {
    private fun frame(active: Boolean): PanelTree {
        val controls = listOf(
            Control(1u, ControlKind.Column(listOf(2u, 20u, 6u)), null),
            Control(2u, ControlKind.Column(listOf(3u, 4u, 5u)), ControlStyle.Device),
            Control(3u, ControlKind.Text("书房电脑"), null),
            Control(4u, ControlKind.Status("在线"), null),
            Control(5u, ControlKind.Button("切换", true), null),
            Control(20u, ControlKind.Column(listOf(21u, 22u, 25u)), ControlStyle.Section),
            Control(21u, ControlKind.Text("文字"), null),
            Control(22u, ControlKind.Column(listOf(23u, 24u)), ControlStyle.Copy),
            Control(23u, ControlKind.Button("复制到手机", true), null),
            Control(24u, ControlKind.Text("复制电脑当前选中的文字"), null),
            Control(25u, ControlKind.Column(listOf(26u, 27u)), ControlStyle.Paste),
            Control(26u, ControlKind.Button("发送到电脑", true), null),
            Control(27u, ControlKind.Text("发送手机剪贴板文字，尝试粘贴"), null),
            Control(6u, ControlKind.Column(listOf(7u, 8u, 12u)), ControlStyle.Section),
            Control(7u, ControlKind.Text("文件"), null),
            Control(8u, ControlKind.Column(listOf(9u, 10u, 11u, 15u)), ControlStyle.Download),
            Control(9u, ControlKind.Text("获取电脑文件"), null),
            Control(10u, ControlKind.Text("正在接收"), ControlStyle.Feedback),
            Control(11u, ControlKind.Status("68%"), ControlStyle.Progress(68u)),
            Control(15u, ControlKind.Button("取消获取", true), null),
            Control(12u, ControlKind.Column(listOf(13u, 14u)), ControlStyle.Upload),
            Control(13u, ControlKind.File, null),
            Control(14u, ControlKind.Text(if (active) "可以发送" else "等待中"), null),
        )
        return PanelTree(if (active) "current" else "previous", 1u, null, controls, null)
    }

    @Test(timeout = 60000)
    fun auxiliaryAndPickerActionsUseTheirOwnNodeAndLatestToken() = withHost {
        val events = LinkedBlockingQueue<Pair<String, UInt>>()
        val ready = mutableStateOf(false)
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                activity.setContent {
                    SynraTheme { _, _ ->
                        Surface(Modifier.fillMaxSize()) {
                            Column(Modifier.safeDrawingPadding().padding(16.dp)) {
                                PluginPanel(frame(ready.value), ready.value, { token, id, _ ->
                                    events.add(token to id)
                                }, { _, _ -> null })
                            }
                        }
                    }
                }
            }
            node("等待中")
            check(!button("切换").isEnabled)
            scenario.onActivity { ready.value = true }
            node("可以发送")
            node("68%")
            for ((label, id) in listOf(
                "切换" to 5u, "复制到手机" to 23u, "发送到电脑" to 26u,
                "取消获取" to 15u, "选择并发送文件" to 13u,
            )) {
                click(label)
                assertEquals("current" to id, events.poll(3, TimeUnit.SECONDS))
            }
        }
    }
}
