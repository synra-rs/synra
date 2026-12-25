package com.synra.app

import androidx.activity.compose.setContent
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import com.synra.app.bindings.*
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class IncomingTest : AppUiFixture() {
    private fun offer() = IncomingTransfer(
        recipient = "@test/files", deferred = false, requestedBy = null, address = "192.168.1.8", packageOffer = false, remainingMs = 115000uL,
        review = null, active = true, token = "one", peerId = "device-a", peerName = "Desk",
        label = "sample.synra", received = 0uL, total = 4096uL, status = TransferStatus.PENDING,
    )

    @Test(timeout = 90000)
    fun waitingRequestCanBeCancelled() = withHost {
        val request = offer().copy(
            requestedBy = "@test/files", status = TransferStatus.REQUESTING, label = "获取文件", total = 0uL,
        )
        val choice = mutableStateOf<ReceiveAction?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    SynraTheme { _, _ ->
                        if (choice.value != null) Text("取消已提交")
                        else TransferRow(request, 0L, true) { choice.value = it }
                    }
                }
            }
            node("来自 Desk · 等待设备响应")
            click("取消接收")
            node("取消已提交")
            assertEquals(ReceiveAction.CANCEL, choice.value)
        }
    }

    @Test(timeout = 90000)
    fun fileExtensionCannotAuthorizeAPackageAndReviewNeedsItsOwnDecision() = withHost {
        val row = mutableStateOf(offer())
        val result = mutableStateOf<ReceiveAction?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    val current = row.value
                    if (result.value != null) Text("已记录")
                    else key(current.token, current.status) {
                        ReceiveDialog(current, true, null) { result.value = it }
                    }
                }
            }
            node("接收文件")
            node("sample.synra")
            node("接收")
            click("稍后处理")
            node("已记录")
            assertEquals(ReceiveAction.LATER, result.value)
            activity.onActivity {
                row.value = offer().copy(recipient = null, packageOffer = true, token = "two", label = "插件包 · @test/tool · 1.0.0")
                result.value = null
            }
            click("接收并审核")
            node("已记录")
            assertEquals(ReceiveAction.ACCEPT, result.value)
            activity.onActivity {
                row.value = row.value.copy(
                    status = TransferStatus.REVIEWING,
                    review = InstallPrompt("Example", null, listOf("storage:local:write")),
                )
                result.value = null
            }
            node("未签名，无法验证发布者身份")
            node("storage:local:write")
            click("接收并启用")
            node("已记录")
            assertEquals(ReceiveAction.INSTALL, result.value)
        }
    }

    @Test(timeout = 120000)
    fun incomingOverlayPreservesTabAndDeferredRequestsRemainOnHome() = withHost { host ->
        val base = host.snapshot()
        val incoming = base.copy(requests = listOf(offer()), prompt = "one")
        val current = mutableStateOf(base)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                val models = ViewModelProvider(owner)
                val plugins = models[PluginViewModel::class.java]
                val requests = models[RequestsViewModel::class.java]
                val model = models[HomeViewModel::class.java]
                val catalog = host.library()
                owner.setContent {
                    SynraScreen(ScreenState(home = current.value, catalog = catalog), true, plugins, requests, model) {}
                }
            }
            for ((tab, marker) in listOf(
                "首页" to "设备概况", "设备" to "扫描设备", "插件" to "导入插件包", "设置" to "外观",
            )) {
                if (tab != "首页") click(tab)
                node(marker)
                activity.onActivity { current.value = incoming }
                node("接收文件")
                activity.onActivity { current.value = incoming.copy(prompt = null, requests = listOf(offer().copy(deferred = true))) }
                node(marker)
            }
            click("首页")
            node("待处理请求")
            node("接收插件 · @test/files")
            node("sample.synra")
            node("接收")
        }
    }
}
