package com.synra.app

import android.content.Intent
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import com.synra.app.bindings.formatDeviceLink
import com.synra.app.bindings.parseDeviceLink

internal fun isDeviceId(text: String) = formatDeviceLink(text) != null
internal fun deviceLink(id: String) = requireNotNull(formatDeviceLink(id))

// Reference identity binds every action to the displayed request, even if the
// same ID is received again after the user dismisses a previous request.
internal class DeviceLink(val id: String?)

internal class DeviceLinks {
    private val pending = MutableStateFlow<DeviceLink?>(null)
    val screen = pending.asStateFlow()

    var rawLink: String? = null
        private set

    fun receive(intent: Intent): Boolean {
        if (intent.action != Intent.ACTION_VIEW || !intent.scheme.equals("synra", ignoreCase = true)) {
            return false
        }
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return true
        val raw = try {
            if (intent.type != null || intent.clipData != null || intent.selector != null ||
                intent.hasExtra(Intent.EXTRA_STREAM) || intent.hasExtra(Intent.EXTRA_TEXT)
            ) null else intent.dataString
        } catch (_: RuntimeException) {
            null
        }
        rawLink = raw
        offer(raw?.let(::parseDeviceLink))
        return true
    }

    internal fun offer(id: String?) {
        pending.update { current ->
            if (current != null && (id == null || current.id == id)) current else DeviceLink(id)
        }
    }

    fun dismiss(request: DeviceLink) = pending.compareAndSet(request, null)
}
