package com.synra.app

import android.os.SystemClock
import android.util.Log
import android.view.ViewTreeObserver
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.synra.app.bindings.TouchConnection
import com.synra.app.bindings.TouchOffer
import com.synra.app.bindings.TouchPhase
import kotlinx.coroutines.*

/** Only this host-owned screen may open or renew a connection. */
@Composable
internal fun GestureArea(request: TouchOffer, finished: () -> Unit) {
    val window = LocalView.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    var revoked by remember(request) { mutableStateOf(false) }
    var confirmed by remember { mutableStateOf(false) }
    var connection by remember { mutableStateOf<TouchConnection?>(null) }
    var active by remember { mutableStateOf(false) }
    val name = remember { request.name().ifBlank { "已配对的电脑" } }
    val target = remember { request.target() }

    fun foreground() = !revoked && window.hasWindowFocus() &&
        lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)

    // The proposal owns the same Rust stop flag as the future connection.
    // Losing focus before connect() returns must still revoke it immediately.
    fun revoke() {
        if (revoked) return
        revoked = true
        request.cancel()
    }

    fun stop() {
        if (revoked) return
        revoke()
        finished()
    }

    BackHandler { stop() }
    DisposableEffect(request, window, lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_PAUSE || event == Lifecycle.Event.ON_STOP) stop()
        }
        lifecycle.addObserver(observer)
        val listener = ViewTreeObserver.OnWindowFocusChangeListener { focused ->
            if (!focused) stop()
        }
        window.viewTreeObserver.addOnWindowFocusChangeListener(listener)
        onDispose {
            lifecycle.removeObserver(observer)
            val tree = window.viewTreeObserver
            if (tree.isAlive) tree.removeOnWindowFocusChangeListener(listener)
            revoke()
            request.close()
        }
    }
    if (confirmed) {
        LaunchedEffect(request) {
            // Retain ownership even if focus is lost during the IO handoff.
            var owned: TouchConnection? = null
            try {
                if (!foreground()) return@LaunchedEffect
                val link = withContext(Dispatchers.IO) { request.connect().also { owned = it } }
                if (!foreground()) return@LaunchedEffect
                if (Log.isLoggable("SynraTouch", Log.DEBUG)) {
                    withContext(Dispatchers.IO) {
                        val start = SystemClock.uptimeMillis()
                        if (link.beginTiming(start.toULong() * 1000uL)) {
                            Log.d("SynraTouch", "anchorMs=" + (SystemClock.uptimeMillis() - start))
                        }
                    }
                }
                if (!foreground()) return@LaunchedEffect
                connection = link
                while (foreground()) {
                    val phase = withContext(Dispatchers.IO) { link.renew() }
                    if (!foreground()) break
                    when (phase) {
                        TouchPhase.PENDING -> delay(180)
                        TouchPhase.ACTIVE -> {
                            active = true
                            delay(300)
                        }
                        TouchPhase.ENDED -> break
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                // A stale proposal or a refused peer requires a fresh user action.
            } finally {
                connection = null
                owned?.stop()
                owned?.let { link ->
                    withContext(NonCancellable + Dispatchers.Default) {
                        link.use { it.timingReport()?.let { report -> Log.d("SynraTouch", report) } }
                    }
                }
                stop()
            }
        }
    }

    Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
            Text(
                when {
                    active -> "正在控制电脑"
                    confirmed -> "等待电脑允许…"
                    else -> "确认控制目标"
                },
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.weight(1f),
            )
            OutlinedButton(::stop) { Text(if (active) "停止控制" else "取消") }
        }
        val link = connection
        if (active && link != null) {
            Text(name, maxLines = 1)
            Text(target, style = MaterialTheme.typography.labelSmall)
            Surface(Modifier.fillMaxWidth().weight(1f), shape = MaterialTheme.shapes.large,
                color = MaterialTheme.colorScheme.surfaceContainerHighest) {
                AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { TouchCaptureView(it, link, ::stop) },
                )
            }
        } else {
            Column(Modifier.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(name, style = MaterialTheme.typography.titleLarge)
                Text(target, style = MaterialTheme.typography.bodyMedium)
                Text("请核对电脑的设备 ID。控制流量未加密，仅在可信局域网使用。")
                if (!confirmed) {
                    Button({ if (foreground()) confirmed = true }, Modifier.fillMaxWidth()) {
                        Text("向这台电脑请求控制")
                    }
                }
            }
        }
    }
}
