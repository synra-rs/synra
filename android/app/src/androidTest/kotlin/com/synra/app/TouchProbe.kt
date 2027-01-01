package com.synra.app

import android.app.UiAutomation
import android.graphics.Rect
import android.os.Build
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.accessibility.AccessibilityNodeInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.filters.SdkSuppress
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/** Exercise the actual Release View from a separate instrumented process. */
@RunWith(AndroidJUnit4::class)
@SdkSuppress(minSdkVersion = 33)
class TouchProbe {
    private val args = InstrumentationRegistry.getArguments()
    private val ui: UiAutomation get() = InstrumentationRegistry.getInstrumentation().uiAutomation

    private data class Screen(val labels: Set<String>, val area: Rect?)

    private fun read(): Screen? {
        ui.clearCache()
        val root = ui.rootInActiveWindow ?: return null
        check(root.packageName?.toString() == "com.synra.app")
        val labels = mutableSetOf<String>()
        var area: Rect? = null
        fun visit(node: AccessibilityNodeInfo) {
            node.text?.let { labels.add(it.toString()) }
            val description = node.contentDescription?.toString()
            if (description != null) labels.add(description)
            if (description?.startsWith("指针触摸区 · ") == true) {
                check(area == null && node.isVisibleToUser)
                area = Rect().also { node.getBoundsInScreen(it) }
            }
            repeat(node.childCount) { i -> node.getChild(i)?.let { visit(it) } }
        }
        visit(root)
        return Screen(labels, area)
    }

    private fun screen(expected: String): Rect? {
        val panel = read() ?: return null
        check(panel.labels.containsAll(listOf("指针触摸区 · $expected", "Synra Lab", "已连接")))
        return panel.area
    }

    private fun awaitStopped() {
        val deadline = SystemClock.uptimeMillis() + 3000
        while (SystemClock.uptimeMillis() < deadline) {
            val panel = read()
            if (panel != null && panel.area == null &&
                panel.labels.any { it == "停止并返回" || it == "选择目标设备" || it == "打开触摸区域" || it == "开始控制" }
            ) return
            SystemClock.sleep(50)
        }
        error("Capture remained active or the panel failed to return after cancellation")
    }

    private inner class Fingers(private val target: String, private val bounds: Rect) {
        private var start = 0L

        fun send(action: Int, count: Int, index: Int = 0, x: Int = 0, y: Int = 0, flags: Int = 0) {
            if (action == MotionEvent.ACTION_DOWN) {
                check(screen(target) == bounds)
                start = SystemClock.uptimeMillis()
            }
            val properties = Array(count) { i ->
                MotionEvent.PointerProperties().apply {
                    id = 3 + i * 2
                    toolType = MotionEvent.TOOL_TYPE_FINGER
                }
            }
            val coords = Array(count) { i ->
                MotionEvent.PointerCoords().apply {
                    this.x = bounds.exactCenterX() + x - 80 + 125 * i
                    this.y = bounds.exactCenterY() + y
                    pressure = 1f
                    size = 1f
                    check(bounds.contains(this.x.toInt(), this.y.toInt()))
                }
            }
            val code = action or (index shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)
            val event = MotionEvent.obtain(
                start, SystemClock.uptimeMillis(), code, count, properties, coords,
                0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, flags,
            )
            try {
                // Synchronous moves also wait for rendering, halving the test rate.
                check(ui.injectInputEvent(event, action != MotionEvent.ACTION_MOVE))
            } finally {
                event.recycle()
            }
        }

        fun twoDown() {
            send(MotionEvent.ACTION_DOWN, 1)
            send(MotionEvent.ACTION_POINTER_DOWN, 2, 1)
        }

        fun twoUp(y: Int = 0, flags: Int = 0) {
            send(MotionEvent.ACTION_POINTER_UP, 2, 1, y = y, flags = flags)
            if (flags != 0) awaitStopped()
            send(MotionEvent.ACTION_UP, 1, y = y)
        }

        fun multitouch() {
            twoDown()
            twoUp()
            SystemClock.sleep(450)
            twoDown()
            repeat(10) { i ->
                send(MotionEvent.ACTION_MOVE, 2, y = 22 * (i + 1))
                SystemClock.sleep(25)
            }
            twoUp(y = 220)
            SystemClock.sleep(450)
            send(MotionEvent.ACTION_DOWN, 1)
            send(MotionEvent.ACTION_UP, 1)
            send(MotionEvent.ACTION_DOWN, 1)
            SystemClock.sleep(300)
            send(MotionEvent.ACTION_MOVE, 1, x = 96)
            SystemClock.sleep(450)
            send(MotionEvent.ACTION_CANCEL, 1, x = 96)
        }

        fun clicks() {
            repeat(24) {
                send(MotionEvent.ACTION_DOWN, 1)
                send(MotionEvent.ACTION_UP, 1)
                SystemClock.sleep(410)
            }
            SystemClock.sleep(450)
            send(MotionEvent.ACTION_DOWN, 1)
            send(MotionEvent.ACTION_CANCEL, 1)
        }

        fun movement() {
            send(MotionEvent.ACTION_DOWN, 1)
            val base = SystemClock.uptimeMillis()
            repeat(120) { i ->
                val next = base + (i + 1) * 1000L / 60L
                SystemClock.sleep((next - SystemClock.uptimeMillis()).coerceAtLeast(0))
                val offset = 5 * (if (i % 60 < 30) i % 60 + 1 else 59 - i % 60)
                send(MotionEvent.ACTION_MOVE, 1, x = offset)
            }
            send(MotionEvent.ACTION_UP, 1)
            SystemClock.sleep(900)
            send(MotionEvent.ACTION_DOWN, 1)
            send(MotionEvent.ACTION_CANCEL, 1)
        }
    }

    @Test(timeout = 30000)
    fun playOnRecordingPeer() {
        val peer = args.getString("touchPeer")
        assumeTrue(peer != null)
        check(peer != null && java.util.UUID.fromString(peer).toString() == peer)
        check(Build.HARDWARE.startsWith("ranchu") || Build.HARDWARE == "goldfish")
        ui.waitForIdle(250, 3000)
        val bounds = checkNotNull(screen(peer)) { "Approve the Release session on the recording peer" }
        val fingers = Fingers(peer, bounds)
        with(fingers) {
            when (args.getString("trace")) {
                "multi" -> multitouch()
                "motion" -> movement()
                "clicks" -> clicks()
                "palm" -> {
                    twoDown()
                    twoUp(flags = MotionEvent.FLAG_CANCELED)
                }
                "third" -> {
                    twoDown()
                    send(MotionEvent.ACTION_POINTER_DOWN, 3, 2)
                    // Require the third contact alone to stop capture before cleaning up.
                    try {
                        awaitStopped()
                    } finally {
                        send(MotionEvent.ACTION_CANCEL, 3)
                    }
                }
                else -> error("Specify multi, motion, clicks, palm or third")
            }
        }
        awaitStopped()
    }
}
