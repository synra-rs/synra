package com.synra.app

import android.content.Intent
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

private const val prefix = "synra://device"
private const val nil = "00000000-0000-0000-0000-000000000000"
private val canonical = Regex("[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")

internal fun isDeviceId(text: String) = text.length == 36 && text != nil && canonical.matches(text)

internal fun deviceLink(id: String): String {
    require(isDeviceId(id))
    return "$prefix?id=$id"
}

// Match the desktop wire format before URI decoding. Never accept an address,
// additional parameters, a pairing instruction or a fragment.
internal fun parseDeviceLink(raw: String): String? {
    val length = prefix.length + "?id=".length + 36
    if (raw.length !in length..(length + 1) || raw.any { it.code > 127 }) return null
    val root = raw.substringBefore("?id=").removeSuffix("/")
    if (!root.equals(prefix, ignoreCase = true)) return null
    return raw.substringAfter("?id=", "").takeIf(::isDeviceId)
}

// Reference identity binds every action to the displayed request, even if the
// same ID is received again after the user dismisses a previous request.
internal class DeviceLink(val id: String?)

internal class DeviceLinks {
    private val pending = MutableStateFlow<DeviceLink?>(null)
    val screen = pending.asStateFlow()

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
        offer(raw)
        return true
    }

    internal fun offer(raw: String?) {
        val id = raw?.let(::parseDeviceLink)
        pending.update { current ->
            if (current != null && (id == null || current.id == id)) current else DeviceLink(id)
        }
    }

    fun dismiss(request: DeviceLink) = pending.compareAndSet(request, null)
}
