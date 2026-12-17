package com.synra.app

import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent

private const val tag = "SynraPanel"

/** Disabled by default. Only static phase names and elapsed time, never UI data or tokens. */
internal fun panelMark(phase: String) {
    if (Log.isLoggable(tag, Log.DEBUG)) {
        Log.d(tag, "$phase atMs=" + SystemClock.elapsedRealtime())
    }
}

@Composable
internal fun Modifier.timeFirstDraw(token: String): Modifier {
    if (!Log.isLoggable(tag, Log.DEBUG)) return this
    return then(remember(token) {
        var first = true
        Modifier.drawWithContent {
            drawContent()
            if (first) {
                first = false
                panelMark("draw")
            }
        }
    })
}
