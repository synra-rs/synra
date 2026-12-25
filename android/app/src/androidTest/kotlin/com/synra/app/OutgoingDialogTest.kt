package com.synra.app

import androidx.activity.compose.setContent
import androidx.compose.material3.Text
import androidx.compose.runtime.mutableStateOf
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import com.synra.app.bindings.SendProblem
import com.synra.app.bindings.FileOffer
import com.synra.app.bindings.SyncOffer
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class OutgoingDialogTest : AppUiFixture() {
    private val warning = "连接未加密。请核对接收设备，仅在可信网络发送非敏感内容。"

    @Test(timeout = 90000)
    fun renamedDestinationDisablesSendingUntilAFreshOffer() = withHost {
        val issue = mutableStateOf<SendProblem?>(null)
        val original = SyncOffer("original", "@example/files", "1.0.0", "01", "工作室", 120000uL)
        val offer = mutableStateOf(original)
        val result = mutableStateOf<Pair<String, Boolean>?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    val current = offer.value
                    val error = destinationError(issue.value)
                    if (result.value == null) {
                        ConfirmSync(current, error) { plan, send -> result.value = plan.token to send }
                    } else {
                        Text("已记录选择")
                    }
                }
            }
            node(warning)
            assertTrue(button("发送插件包").isEnabled)
            activity.onActivity { issue.value = SendProblem.RENAMED }
            node("目标设备名称已变化，请取消后重新核对。")
            assertFalse(button("发送插件包").isEnabled)
            assertNull(result.value)
            activity.onActivity {
                offer.value = original.copy(token = "fresh")
                issue.value = null
            }
            node(warning)
            click("发送插件包")
            node("已记录选择")
            assertEquals("fresh" to true, result.value)
        }
    }

    @Test(timeout = 90000)
    fun attachmentShowsTheWarningEvenWhenDetailsOverflow() = withHost {
        val file = FileOffer("file", "@example/files", "01", "工作室", "文件".repeat(100), 1uL, 90000uL)
        val approved = mutableStateOf<Boolean?>(null)
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            activity.onActivity { owner ->
                owner.setContent {
                    if (approved.value == null) {
                        ConfirmAttachment(file, null) { _, send -> approved.value = send }
                    } else {
                        Text("已记录选择")
                    }
                }
            }
            node("文件将通过配对验证的加密连接发送。请核对设备和接收插件。")
            node("目标设备  工作室")
            click("取消")
            node("已记录选择")
            assertEquals(false, approved.value)
        }
    }
}
