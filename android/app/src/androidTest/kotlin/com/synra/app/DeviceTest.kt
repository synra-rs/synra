package com.synra.app

import androidx.activity.compose.setContent
import androidx.compose.material3.Text
import androidx.compose.runtime.mutableStateOf
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import com.synra.app.bindings.Device
import com.synra.app.bindings.DeviceAction
import com.synra.app.bindings.PairPrompt
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class DeviceTest : AppUiFixture() {
    @Test
    fun searchPreservesGroupsAndFindsOfflineHistory() {
        val nearby = Device("01", "工作室", "desktop", true, DeviceGroup.NEARBY, false)
        val paired = Device("02", "Tablet", "mobile", true, DeviceGroup.PAIRED, true)
        val blocked = Device("03", "Tablet", "mobile", true, DeviceGroup.BLOCKED, false)
        val old = Device("A4", "旧电脑", "desktop", false, DeviceGroup.HISTORY, false)
        val all = listOf(nearby, paired, blocked, old)
        val id = "abcdef01-2345-4678-9abc-123456789abc"
        val exact = nearby.copy(id = id)
        val ambiguous = listOf(paired.copy(name = id, platform = id), exact)
        assertEquals(listOf(exact), filterDevices(ambiguous, DeviceGroup.ALL, id))
        assertTrue(filterDevices(ambiguous, DeviceGroup.PAIRED, id).isEmpty())
        assertEquals(ambiguous, filterDevices(ambiguous, DeviceGroup.ALL, "abcdef01"))
        assertSame(all, filterDevices(all, DeviceGroup.ALL, "  "))
        assertEquals(listOf(nearby), filterDevices(all, DeviceGroup.NEARBY, "工作"))
        assertEquals(listOf(paired), filterDevices(all, DeviceGroup.PAIRED, "tableT"))
        assertEquals(listOf(blocked), filterDevices(all, DeviceGroup.BLOCKED, "MOBILE"))
        assertEquals(listOf(old), filterDevices(all, DeviceGroup.HISTORY, " a4 "))
        assertTrue(filterDevices(all, DeviceGroup.BLOCKED, "旧电脑").isEmpty())
    }

    @Test(timeout = 90000)
    fun clearHistoryReviewsAllAndOnlyCurrentHistory() = withHost { host ->
        val home = host.snapshot()
        val first = Device("01", "旧电脑", "desktop", false, DeviceGroup.HISTORY, false)
        val second = first.copy(id = "02", name = "旧手机")
        val retained = listOf(
            first.copy(id = "03", group = DeviceGroup.PAIRED),
            first.copy(id = "04", group = DeviceGroup.BLOCKED),
            first.copy(id = "05", group = DeviceGroup.NEARBY, nearby = true),
        )
        val rows = mutableStateOf(retained + first + second)
        val cleared = mutableStateOf<List<Device>?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    ScanHeader(
                        home.copy(devices = rows.value),
                        ready = true,
                        clearHistory = {
                            cleared.value = it
                            rows.value = retained
                        },
                        submit = { error("unexpected scan") },
                    )
                }
            }
            fun review(count: Int) {
                click("更多设备操作")
                click("清空失效")
                node("清空所有曾见记录？")
                node("共 $count 条曾见记录")
            }
            review(2)
            click("取消")
            review(2)
            activity.onActivity {
                rows.value = retained + first.copy(group = DeviceGroup.NEARBY, nearby = true) + second
            }
            node("扫描设备")
            assertNull(cleared.value)
            review(1)
            click("确认清空")
            click("更多设备操作")
            assertFalse(button("清空失效").isEnabled)
            assertEquals(listOf(second), cleared.value)
        }
    }

    @Test(timeout = 90000)
    fun removingHistoryRequiresConfirmationAndStopsWhenRediscovered() = withHost {
        val history = Device("04", "旧电脑", "desktop", false, DeviceGroup.HISTORY, false)
        val row = mutableStateOf(history)
        val removed = mutableStateOf<Device?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    if (removed.value == null) {
                        DeviceRow(row.value, true, pair = { error("unexpected pair") }) { removed.value = it }
                    } else Text("已移除记录")
                }
            }
            fun review() {
                click("旧电脑")
                click("移除记录")
                node("确认移除记录？")
            }
            review()
            click("取消")
            review()
            activity.onActivity { row.value = history.copy(group = DeviceGroup.NEARBY, nearby = true) }
            node("配对")
            assertNull(removed.value)
            activity.onActivity { row.value = history }
            review()
            click("移除记录")
            node("已移除记录")
            assertEquals(history, removed.value)
        }
    }

    @Test(timeout = 90000)
    fun aChangedDeviceNeedsFreshConfirmation() = withHost {
        val original = Device("01", "办公室", "desktop", false, DeviceGroup.PAIRED, false)
        val row = mutableStateOf(original)
        val result = mutableStateOf<Device?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    if (result.value == null) {
                        DeviceRow(row.value, true, pair = { error("unexpected pair") }) {
                            result.value = it
                        }
                    } else {
                        Text("已记录选择")
                    }
                }
            }
            click("办公室")
            click("解除配对")
            node("确认解除配对？")
            val renamed = original.copy(name = "工作室")
            activity.onActivity { row.value = renamed }
            click("工作室")
            click("解除配对")
            node("确认解除配对？")
            val blocked = renamed.copy(group = DeviceGroup.BLOCKED)
            activity.onActivity { row.value = blocked }
            click("工作室")
            node("解除屏蔽")
            assertNull(result.value)
            click("解除屏蔽")
            node("确认解除屏蔽？")
            click("解除屏蔽")
            node("已记录选择")
            assertEquals(blocked, result.value)
        }
    }

    @Test(timeout = 90000)
    fun aNewPairRequestNeverInheritsABlockConfirmation() = withHost {
        val peer = "12345678-1234-4123-8123-123456789abc"
        val first = PairPrompt("first", true, peer, "测试设备", "012345")
        val prompt = mutableStateOf(first)
        val result = mutableStateOf<Pair<DeviceAction, String>?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    if (result.value == null) {
                        PairDialog(prompt.value, true) { action, request -> result.value = action to request }
                    } else {
                        Text("已记录选择")
                    }
                }
            }
            node(peer)
            node("012345")
            node("请使用可信网络。文字和插件同步仍为明文。")
            node("配对不会自动授予插件权限。")
            for (label in listOf("拒绝并屏蔽", "拒绝", "确认配对")) {
                val bounds = android.graphics.Rect()
                button(label).getBoundsInScreen(bounds)
                val density = runner.targetContext.resources.displayMetrics.density
                assertTrue("$label is clipped: $bounds", bounds.height() >= 40 * density)
            }
            click("拒绝并屏蔽")
            node("确认屏蔽")
            node(peer)
            val nextPeer = "fedcba98-4321-4123-8123-123456789abc"
            activity.onActivity {
                prompt.value = first.copy(request = "second", peerId = nextPeer, code = "654321")
            }
            node(nextPeer)
            node("654321")
            assertNull(result.value)
            click("拒绝并屏蔽")
            click("返回核对")
            node("654321")
            assertNull(result.value)
            click("拒绝并屏蔽")
            node("确认屏蔽")
            node(nextPeer)
            click("确认屏蔽")
            node("已记录选择")
            assertEquals(DeviceAction.BLOCK to "second", result.value)
        }
    }

    // Accessibility polling can miss the short discovery burst on a busy emulator.
    // Keep a stable active request here, and exercise the real timeout below.
    @Test(timeout = 90000)
    fun cancelPassesTheVisibleScanRequest() = withHost { host ->
        val home = host.snapshot()
        val captured = mutableStateOf<String?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    val request = if (captured.value == null) "active" else null
                    ScanHeader(home.copy(scanRequest = request), true, { error("unexpected clear") }) {
                        captured.value = it
                    }
                }
            }
            click("取消扫描")
            node("扫描设备")
            assertEquals("active", captured.value)
        }
    }

    @Test(timeout = 120000)
    fun scanAndEditLocalIdentity() = withHost { host ->
        val original = host.snapshot()
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            click("设备")
            click("扫描设备")
            node("本次扫描已结束")
            node("扫描设备")
            assertNull(host.snapshot().scanRequest)
            click("设置")
            click("本机设置")
            node(original.localId)
            input("名".repeat(22))
            node("名称超过 64 字节")
            assertFalse(button("保存").isEnabled)
            input("  ")
            node("请输入设备名称")
            input("新手机")
            node("9 / 64 字节")
            activity.recreate()
            node("新手机")
            host.renameDevice(original.epoch, original.localName, "外部名称")
            node("本机名称已变化，请重新核对。")
            assertFalse(button("保存").isEnabled)
            click("载入当前名称")
            node("外部名称")
            input("草稿")
            node("6 / 64 字节")
            click("取消")
            click("继续编辑")
            node("草稿")
            click("取消")
            click("放弃修改")
            node("外部名称")
            assertEquals("外部名称", host.snapshot().localName)
            click("本机设置")
            val edge = "名".repeat(20) + "🦀"
            input(" $edge ")
            node("64 / 64 字节")
            click("保存")
            node(edge)
            assertEquals(edge, host.snapshot().localName)
            assertEquals(original.localId, host.snapshot().localId)
        }
    }
}
