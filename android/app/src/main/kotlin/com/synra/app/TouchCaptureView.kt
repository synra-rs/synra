package com.synra.app

import android.annotation.SuppressLint
import android.content.Context
import android.os.Build
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import com.synra.app.bindings.*
import kotlinx.coroutines.*

/** One attachment, one geometry, one reader. Raw input never waits for Wasm. */
@SuppressLint("ViewConstructor") // Created by AndroidView only. XML cannot supply a live connection.
internal class TouchCaptureView(
    context: Context,
    private val link: TouchConnection,
    private val stop: () -> Unit,
) : View(context) {
    private var consumer: Job? = null
    private var pad: TouchPad? = null
    private var framePending = false
    private var ended = false
    private fun now() = SystemClock.uptimeMillis().toULong() * 1000uL
    private fun bounds() = TouchBounds(width.toUInt(), height.toUInt(), resources.displayMetrics.density.toDouble())

    private val frame = Runnable {
        framePending = false
        tick()
    }
    private val hold = Runnable { tick() }

    init {
        contentDescription = context.label("电脑指针触摸区", "Computer pointer touch area")
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (ended) return
        if (consumer != null) return finish()
        if (w <= 0 || h <= 0) return
        val area = bounds()
        consumer = MainScope().launch {
            var owned: TouchPad? = null
            try {
                val reader = withContext(Dispatchers.IO) { link.capture(area).also { owned = it } }
                pad = reader
                while (isActive) {
                    val at = withContext(Dispatchers.Default) { reader.dispatch() }
                    removeCallbacks(hold)
                    if (at != null) {
                        val remaining = (at.toLong() - now().toLong()).coerceAtLeast(0)
                        postDelayed(hold, (remaining + 999) / 1000)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // The reader fails closed on a stale page or a rejected batch.
            } finally {
                pad = null
                owned?.cancel()
                owned?.close()
                finish()
            }
        }
    }

    private inline fun sample(action: (TouchPad) -> Boolean) {
        val reader = pad ?: return
        try {
            if (action(reader) && !framePending) {
                framePending = true
                postOnAnimation(frame)
            }
        } catch (_: Exception) {
            finish()
        }
    }

    private fun tick() = sample { it.tick(now()) }

    // There is no View click action. Only the guest can assign meaning to a contact.
    // The accessible stop button is outside this raw surface.
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (ended || pad == null) return false
        // Palm rejection can flag a pointer-up as cancelled without ACTION_CANCEL.
        val cancelled = Build.VERSION.SDK_INT >= 33 && event.flags and MotionEvent.FLAG_CANCELED != 0
        if (cancelled || !hasWindowFocus() || event.pointerCount !in 1..2) {
            finish()
            return true
        }
        fun changedId() = event.getPointerId(event.actionIndex).toUInt()
        val change = when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> TouchChange.Down(changedId())
            MotionEvent.ACTION_MOVE -> TouchChange.Move
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> TouchChange.Up(changedId())
            else -> {
                finish()
                return true
            }
        }
        fun point(i: Int) = TouchPoint(
            event.getPointerId(i).toUInt(), event.getX(i).toDouble(), event.getY(i).toDouble(),
        )
        sample { it.input(now(), bounds(), change, point(0), if (event.pointerCount == 2) point(1) else null) }
        return true
    }

    private fun finish(notify: Boolean = true) {
        if (ended) return
        ended = true
        removeCallbacks(frame)
        removeCallbacks(hold)
        pad?.cancel()
        consumer?.cancel()
        if (notify) stop()
    }

    override fun onDetachedFromWindow() {
        finish(notify = false)
        super.onDetachedFromWindow()
    }
}
