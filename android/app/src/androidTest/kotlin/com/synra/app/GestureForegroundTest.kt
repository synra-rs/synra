package com.synra.app

import android.app.AlertDialog
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import com.synra.app.bindings.NoHandle
import com.synra.app.bindings.TouchConnection
import com.synra.app.bindings.TouchOffer
import com.synra.app.bindings.TouchPhase
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/** Drive the real Compose owner with an IO handoff we can hold past a pause. */
@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class GestureForegroundTest : AppUiFixture() {
    private class Owner : LifecycleOwner {
        override val lifecycle = LifecycleRegistry(this)
    }

    private class Connection : TouchConnection(NoHandle) {
        val stopped = CountDownLatch(1)
        val renewed = AtomicInteger()
        override fun renew(): TouchPhase {
            renewed.incrementAndGet()
            return TouchPhase.PENDING
        }
        override fun stop() = stopped.countDown()
        override fun beginTiming(platformUs: ULong) = false
        override fun timingReport(): String? = null
    }

    private class Proposal : TouchOffer(NoHandle) {
        val cancellations = AtomicInteger()
        val entered = CountDownLatch(1)
        val unblock = CountDownLatch(1)
        val link = Connection()
        override fun name() = "测试电脑"
        override fun target() = "12345678-1234-4123-8123-123456789abc"
        override fun cancel() { cancellations.incrementAndGet() }
        override fun connect(): TouchConnection {
            entered.countDown()
            check(unblock.await(20, TimeUnit.SECONDS))
            return link
        }
    }

    private fun show(activity: ActivityScenario<MainActivity>, request: Proposal): Owner {
        lateinit var owner: Owner
        activity.onActivity { screen ->
            owner = Owner()
            owner.lifecycle.currentState = Lifecycle.State.RESUMED
            screen.setContent {
                CompositionLocalProvider(LocalLifecycleOwner provides owner) {
                    Column(Modifier.safeDrawingPadding()) {
                        var finished by remember { mutableStateOf(false) }
                        if (finished) Text("本轮控制已停止")
                        else GestureArea(request) { finished = true }
                    }
                }
            }
        }
        node("正在连接电脑…")
        return owner
    }

    @Test(timeout = 60000)
    fun pauseRevokesBeforeTheWorkerReturnsEvenWhenFocusDoesNotChange() = withHost {
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            val request = Proposal()
            val owner = show(activity, request)
            try {
                assertTrue(request.entered.await(8, TimeUnit.SECONDS))
                activity.onActivity { screen ->
                    assertTrue(screen.hasWindowFocus())
                    owner.lifecycle.currentState = Lifecycle.State.STARTED
                    assertEquals(1, request.cancellations.get())
                    owner.lifecycle.currentState = Lifecycle.State.RESUMED
                }
                node("本轮控制已停止")
            } finally {
                request.unblock.countDown()
            }
            assertTrue(request.link.stopped.await(8, TimeUnit.SECONDS))
            assertEquals(0, request.link.renewed.get())
            assertEquals(1, request.cancellations.get())
        }
    }

    @Test(timeout = 60000)
    fun losingFocusCancelsAConnectingOfferWithoutWaitingForPause() = withHost {
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            val request = Proposal()
            val owner = show(activity, request)
            assertTrue(request.entered.await(8, TimeUnit.SECONDS))
            lateinit var dialog: AlertDialog
            activity.onActivity { screen ->
                dialog = AlertDialog.Builder(screen).setMessage("窗口焦点测试")
                    .setPositiveButton("关闭测试窗口", null).show()
            }
            node("窗口焦点测试")
            activity.onActivity {
                assertEquals(Lifecycle.State.RESUMED, owner.lifecycle.currentState)
                assertEquals(1, request.cancellations.get())
                dialog.dismiss()
            }
            node("本轮控制已停止")
            request.unblock.countDown()
            assertTrue(request.link.stopped.await(8, TimeUnit.SECONDS))
            assertEquals(0, request.link.renewed.get())
            assertEquals(1, request.cancellations.get())
        }
    }
}
