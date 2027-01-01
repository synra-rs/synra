package com.synra.app

import android.app.UiAutomation
import android.graphics.Rect
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.InputDevice
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Optional black-box check. The foreground release APK is separate from the test runner. */
@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class HotkeyProbe {
    private val args = InstrumentationRegistry.getArguments()
    private val ui: UiAutomation get() = InstrumentationRegistry.getInstrumentation().uiAutomation

    private data class Button(val bounds: Rect, val ready: Boolean, val receipt: Boolean)

    private fun read(target: String): Button? {
        ui.clearCache()
        val root = ui.rootInActiveWindow ?: return null
        check(root.packageName?.toString() == "com.synra.app")
        var matched = false
        var receipt = false
        var key: AccessibilityNodeInfo? = null
        fun visit(node: AccessibilityNodeInfo) {
            when ((node.contentDescription ?: node.text)?.toString()) {
                "目标设备 · Synra Lab · $target" -> matched = true
                "Synra Lab · 复制 · 已执行" -> receipt = true
                "复制", "复制…" -> key = node
            }
            repeat(node.childCount) { i -> node.getChild(i)?.let { visit(it) } }
        }
        visit(root)
        if (!matched || key == null) return null
        var item = checkNotNull(key)
        val ready = (item.contentDescription ?: item.text).toString() == "复制"
        if (item.contentDescription == null) item = item.parent ?: return null
        // AccessKit can expose ACTION_CLICK without setting Android's clickable flag.
        val canClick = item.actionList.any { it.id == AccessibilityNodeInfo.ACTION_CLICK }
        if (ready && !item.isClickable && !canClick) return null
        return Button(Rect().also { item.getBoundsInScreen(it) }, ready && item.isEnabled, receipt)
    }

    private fun tap(bounds: Rect) {
        val start = SystemClock.uptimeMillis()
        for (action in intArrayOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
            val event = MotionEvent.obtain(
                start, SystemClock.uptimeMillis(), action, bounds.exactCenterX(), bounds.exactCenterY(), 0,
            )
            try {
                event.source = InputDevice.SOURCE_TOUCHSCREEN
                check(ui.injectInputEvent(event, true))
            } finally {
                event.recycle()
            }
        }
    }

    // A quick reply may replace the pending state between two accessibility reads.
    // Measure the whole sequence separately. Never infer per-tap success from old text.
    private fun batch(target: String, bounds: Rect, count: Int, gap: Long) {
        check(gap in 150..1000)
        repeat(count) {
            val before = checkNotNull(read(target))
            check(before.ready && before.bounds == bounds)
            val start = SystemClock.elapsedRealtime()
            Log.i("SynraProbe", "inject atMs=" + start)
            tap(bounds)
            SystemClock.sleep((gap - (SystemClock.elapsedRealtime() - start)).coerceAtLeast(0))
        }
        val last = checkNotNull(read(target))
        check(last.ready && last.receipt)
        Log.i("SynraProbe", "batch=$count finalReceipt=true")
    }

    @Test(timeout = 240000)
    fun measureOnTestPeer() {
        val target = args.getString("recordingPeer")
        assumeTrue(target != null)
        check(target != null && target.matches(Regex("[0-9a-f]{8}")))
        check(Build.HARDWARE.startsWith("ranchu") || Build.HARDWARE == "goldfish")
        val count = args.getString("samples", "10").toInt()
        val gap = args.getString("intervalMs", "0").toLong()
        check(count in 1..100 && gap in 0..2000)
        ui.waitForIdle(250, 3000)
        val deadline = SystemClock.elapsedRealtime() + 3000
        var panel = read(target)
        while (panel == null && SystemClock.elapsedRealtime() < deadline) {
            SystemClock.sleep(50)
            panel = read(target)
        }
        val initial = checkNotNull(panel) { "Open the release Hotkey panel on the recording peer" }
        check(initial.ready)
        if (args.getString("batch") == "true") {
            return batch(target, initial.bounds, count, gap)
        }
        var pending: Long? = null
        var next = SystemClock.elapsedRealtime()
        var sent = 0
        var blocked = 0
        var observedWait = false
        var confirmed = 0
        while (sent < count || pending != null) {
            val button = read(target)
            val now = SystemClock.elapsedRealtime()
            if (button == null) {
                check(now < next + 6000) { "Lost test panel" }
                SystemClock.sleep(20)
                continue
            }
            val start = pending
            if (start != null) {
                if (!button.ready) observedWait = true
                if (observedWait && button.ready && button.receipt) {
                    Log.i("SynraProbe", "receiptMs=" + (now - start) + " atMs=" + now)
                    pending = null
                    confirmed++
                } else if (now - start > 5500) {
                    Log.i("SynraProbe", "unconfirmed")
                    pending = null
                }
            }
            if (sent < count && now >= next && (gap > 0 || pending == null)) {
                check(initial.bounds == button.bounds) { "Button moved" }
                if (!button.ready || pending != null) {
                    blocked++
                } else {
                    pending = now
                    observedWait = false
                }
                Log.i("SynraProbe", "inject atMs=" + now)
                tap(button.bounds)
                Log.i("SynraProbe", "injected atMs=" + SystemClock.elapsedRealtime())
                next = now + gap
                sent++
            }
            SystemClock.sleep(20)
        }
        Log.i("SynraProbe", "taps=$sent busy=$blocked confirmed=$confirmed")
    }
}
