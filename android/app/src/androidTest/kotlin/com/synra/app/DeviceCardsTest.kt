package com.synra.app

import android.graphics.Rect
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
class DeviceCardsTest : AppUiFixture() {
    private fun frame(get: Boolean): PanelTree {
        val controls = mutableListOf<Control>()
        fun group(id: UInt, role: ControlStyle, nodes: List<UInt>) {
            controls.add(Control(id, ControlKind.Column(nodes), role))
        }
        fun text(id: UInt, label: String) {
            controls.add(Control(id, ControlKind.Text(label), null))
        }
        fun action(id: UInt, label: String) {
            controls.add(Control(id, ControlKind.Button(label, true), null))
        }
        controls.add(Control(1u, ControlKind.Column(listOf(43u, 42u)), null))
        group(43u, ControlStyle.Device, listOf(87u, 80u, 90u, 84u))
        group(87u, ControlStyle.Menu, listOf(88u, 89u))
        if (get) {
            action(88u, "发送")
            controls.add(Control(89u, ControlKind.Status("获取"), null))
        } else {
            controls.add(Control(88u, ControlKind.Status("发送"), null))
            action(89u, "获取")
        }
        action(90u, if (get) "←" else "→")
        group(80u, ControlStyle.Device, listOf(81u, 82u, 83u))
        text(81u, "📱")
        controls.add(Control(82u, ControlKind.Status("本设备"), null))
        text(83u, "手机")
        group(84u, ControlStyle.Device, listOf(85u, 86u, 5u))
        text(85u, "💻")
        controls.add(Control(86u, ControlKind.Status("目标设备"), null))
        action(5u, "书房电脑 ⌄")
        group(42u, ControlStyle.ItemList, if (get) listOf(44u, 46u) else listOf(45u, 47u))
        group(44u, ControlStyle.Copy, listOf(20u, 52u))
        action(20u, "获取文字")
        text(52u, "复制对方选中的文字")
        group(45u, ControlStyle.Paste, listOf(21u, 53u))
        action(21u, "发送文字")
        text(53u, "发送剪贴板并尝试粘贴")
        group(46u, ControlStyle.Download, listOf(22u, 55u))
        action(22u, "获取文件")
        text(55u, "保存对方选中的文件")
        group(47u, ControlStyle.Upload, listOf(23u, 57u))
        controls.add(Control(23u, ControlKind.File, null))
        text(57u, "选择一个文件，确认后发送")
        return PanelTree(if (get) "get" else "send", 1u, if (get) null else 23u, controls, null)
    }

    @Test(timeout = 60000)
    fun changingDirectionPreservesPositionsAndUsesTheCurrentToken() = withHost {
        val events = LinkedBlockingQueue<Pair<String, UInt>>()
        val receiving = mutableStateOf(false)
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            scenario.onActivity { activity ->
                activity.setContent {
                    SynraTheme { _, _ ->
                        Surface(Modifier.fillMaxSize()) {
                            Column(Modifier.safeDrawingPadding().padding(16.dp)) {
                                PluginPanel(frame(receiving.value), true, { token, id, _ ->
                                    when (id) {
                                        88u -> receiving.value = false
                                        89u -> receiving.value = true
                                        90u -> receiving.value = !receiving.value
                                    }
                                    events.add(token to id)
                                }, { _, _ -> null })
                            }
                        }
                    }
                }
            }
            fun bounds(label: String) = Rect().also { node(label).getBoundsInScreen(it) }
            val local = bounds("本设备")
            val target = bounds("目标设备")
            check(local.right < target.left)
            fun verifyPosition(arrow: String) {
                val center = bounds(arrow)
                check(center.centerX() in local.right..target.left)
                assertEquals(local, bounds("本设备"))
                assertEquals(target, bounds("目标设备"))
            }
            fun checkAction(label: String, token: String, id: UInt) {
                click(label)
                assertEquals(token to id, events.poll(3, TimeUnit.SECONDS))
            }
            verifyPosition("→")
            check(bounds("发送文字").top > target.bottom)
            checkAction("发送文字", "send", 21u)
            checkAction("发送文件", "send", 23u)
            checkAction("获取", "send", 89u)
            verifyPosition("←")
            checkAction("获取文字", "get", 20u)
            checkAction("获取文件", "get", 22u)
            checkAction("书房电脑 ⌄", "get", 5u)
            checkAction("←", "get", 90u)
            verifyPosition("→")
            checkAction("→", "send", 90u)
            verifyPosition("←")
            checkAction("发送", "get", 88u)
            verifyPosition("→")
        }
    }
}
