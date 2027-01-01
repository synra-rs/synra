package com.synra.app

import android.app.AlertDialog
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewTreeObserver
import android.widget.FrameLayout
import android.widget.TextView
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import com.synra.app.TouchCaptureView
import com.synra.app.bindings.TouchConnection
import com.synra.app.bindings.TouchOffer
import com.synra.app.bindings.TouchPhase
import com.synra.app.bindings.PlatformPresenter
import kotlinx.coroutines.*

/** One foreground owner. A lost window or gesture never resumes remote input. */
internal class TouchBridge : PlatformPresenter, DefaultLifecycleObserver {
    internal val exports = DocumentExports()
    override fun exportFile(reader: com.synra.app.bindings.FileExport): Boolean? =
        if (reader.isOpen()) reader.use { documentViewer.open(it) } else exports.save(reader)

    private val documentViewer = DocumentViewer { active }

    override fun notifications() {
        main.post {
            val activity = active ?: return@post
            activity.startActivity(android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, activity.packageName))
        }
    }

    private val main = Handler(Looper.getMainLooper())
    @Volatile private var active: MainActivity? = null
    private var current: Capture? = null

    override fun onResume(owner: LifecycleOwner) {
        active = owner as MainActivity
    }

    override fun onPause(owner: LifecycleOwner) {
        if (active !== owner) return
        active = null
        current?.stop()
    }

    override fun present(offer: TouchOffer) {
        main.post {
            val owner = active
            if (owner == null || owner.isFinishing || !owner.hasWindowFocus() || current != null) {
                offer.close()
                return@post
            }
            val view = Capture(owner, offer)
            current = view
            view.show()
        }
    }

    private inner class Capture(val owner: MainActivity, val offer: TouchOffer) {
        private val frame = FrameLayout(owner)
        private val dialog = AlertDialog.Builder(owner)
            .setTitle(offer.name().ifBlank { owner.label("触摸区域", "Touch area") })
            .setView(frame)
            .setNegativeButton(owner.label("停止", "Stop"), null)
            .setPositiveButton(owner.label("连接", "Connect"), null)
            .create()
        private val focus = ViewTreeObserver.OnWindowFocusChangeListener { if (!it) stop() }
        private var task: Job? = null

        fun show() {
            frame.addView(TextView(owner).apply {
                setPadding(40, 30, 40, 30)
                text = owner.label(owner.getString(R.string.touch_target, offer.target()),
                    offer.target() + "\n\nControl traffic is unencrypted. Use only on a trusted network.")
            })
            dialog.setOnDismissListener { stop() }
            dialog.show()
            frame.viewTreeObserver.addOnWindowFocusChangeListener(focus)
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).apply {
                setOnClickListener {
                    if (task != null || current !== this@Capture || !frame.hasWindowFocus()) return@setOnClickListener
                    isEnabled = false
                    text = owner.label("连接中…", "Connecting…")
                    task = owner.lifecycleScope.launch { connect() }
                }
            }
        }

        fun stop() {
            if (current !== this) return
            current = null
            offer.cancel()
            task?.cancel()
            if (task == null) offer.close()
            if (frame.viewTreeObserver.isAlive) frame.viewTreeObserver.removeOnWindowFocusChangeListener(focus)
            dialog.dismiss()
        }

        private suspend fun connect() {
            var owned: TouchConnection? = null
            try {
                val link = withContext(Dispatchers.IO) { offer.connect().also { owned = it } }
                if (Log.isLoggable("SynraTouch", Log.DEBUG)) {
                    link.beginTiming(SystemClock.uptimeMillis().toULong() * 1000uL)
                }
                var capturing = false
                while (active === owner && current === this && frame.hasWindowFocus()) {
                    val phase = withContext(Dispatchers.IO) { link.renew() }
                    if (current !== this || !frame.hasWindowFocus()) break
                    when (phase) {
                        TouchPhase.PENDING -> delay(180)
                        TouchPhase.ACTIVE -> {
                            if (!capturing) {
                                dialog.getButton(AlertDialog.BUTTON_POSITIVE).text = owner.label("已连接", "Connected")
                                dialog.window?.setLayout(MATCH_PARENT, MATCH_PARENT)
                                frame.removeAllViews()
                                val surface = TouchCaptureView(owner, link, ::stop)
                                surface.contentDescription = "${surface.contentDescription} · ${offer.target()}"
                                frame.addView(surface, MATCH_PARENT, MATCH_PARENT)
                                capturing = true
                            }
                            delay(300)
                        }
                        TouchPhase.ENDED -> break
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                // Revoked proposals require a new user activation.
            } finally {
                stop()
                owned?.stop()
                offer.close()
                withContext(NonCancellable + Dispatchers.IO) {
                    owned?.use { it.timingReport()?.let { report -> Log.d("SynraTouch", report) } }
                }
            }
        }
    }
}
