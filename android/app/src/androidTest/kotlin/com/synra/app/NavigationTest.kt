package com.synra.app

import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class NavigationTest : AppUiFixture() {
    @Test(timeout = 90000)
    fun homeShortcutsAndTabsSurviveRecreation() = withHost {
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            node("设备概况")
            click("收件箱")
            node("文件收件箱")
            activity.recreate()
            click("返回")
            click("发现设备")
            node("扫描设备")
            click("插件")
            node("导入插件包")
            click("设置")
            node("外观")
            activity.recreate()
            node("本机设置")
            click("首页")
            node("接收任务")
        }
    }
}
