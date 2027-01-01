package com.synra.app

import android.app.AlertDialog
import androidx.lifecycle.Lifecycle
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

/** Drive the Android dialog with an IO handoff we can hold past a pause. */
@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class GestureForegroundTest {
    private val ui get() = androidx.test.platform.app.InstrumentationRegistry.getInstrumentation().uiAutomation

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

    @Test(timeout = 60000)
    fun pauseRevokesBeforeTheWorkerReturns() = exercise { activity ->
        activity.moveToState(Lifecycle.State.STARTED)
        activity.moveToState(Lifecycle.State.RESUMED)
    }

    @Test(timeout = 60000)
    fun losingFocusCancelsAConnectingOfferWithoutWaitingForPause() = exercise { activity ->
        lateinit var dialog: AlertDialog
        activity.onActivity {
            dialog = AlertDialog.Builder(it).setMessage("窗口焦点测试").show()
        }
        DevicePageTest.await(ui, "窗口焦点测试")
        activity.onActivity {
            assertEquals(Lifecycle.State.RESUMED, it.lifecycle.currentState)
            dialog.dismiss()
        }
    }

    private fun exercise(interrupt: (ActivityScenario<MainActivity>) -> Unit) {
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            DevicePageTest.await(ui, "=设备")
            val request = Proposal()
            try {
                activity.onActivity { (it.application as SynraApplication).touch.present(request) }
                DevicePageTest.tap(ui, "=连接")
                assertTrue(request.entered.await(8, TimeUnit.SECONDS))
                interrupt(activity)
                assertEquals(1, request.cancellations.get())
            } finally {
                request.unblock.countDown()
            }
            assertTrue(request.link.stopped.await(8, TimeUnit.SECONDS))
            assertEquals(0, request.link.renewed.get())
            assertEquals(1, request.cancellations.get())
        }
    }
}
