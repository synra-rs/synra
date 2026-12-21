package com.synra.app

import com.synra.app.bindings.ExtensionKey
import com.synra.app.bindings.MobileException
import com.synra.app.bindings.MobileHost
import com.synra.app.bindings.SendProblem
import com.synra.app.bindings.SyncOffer
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal const val sendingPackage = "等待对方接收插件包…"

internal fun packageResult(send: Boolean, decide: () -> Unit): PluginState {
    return try {
        decide()
        PluginState(notice = if (send) "插件同步已完成。" else null)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        val message = when {
            !send -> "确认请求已失效，未发送插件包。"
            e is MobileException.Stale || e is MobileException.SyncNotSent ->
                "插件包未发送。请检查插件状态和设备连接后重新确认。"
            e is MobileException.SyncStopped ->
                "插件包传输已中止。请检查设备连接和插件状态后重试。"
            e is MobileException.SyncDeclined -> "对方已拒收或取消接收插件包。"
            else -> "未确认送达。请先核对对方的接收记录，避免重复发送。"
        }
        PluginState(error = message)
    }
}

/** Outgoing requests made from the trusted manager, separate from guest page leases. */
internal class PackageSender(
    private val owner: SynraApplication,
    private val scope: CoroutineScope,
    private val state: MutableStateFlow<PluginState>,
) {
    private var generation = 0L
    private var pending: MobileHost? = null

    fun problem(token: String): SendProblem? {
        val host = pending ?: return SendProblem.EXPIRED
        return host.syncProblem(token)
    }

    fun prepare(key: ExtensionKey, peer: String) {
        if (state.value.busy || state.value.offer != null) return
        val started = generation
        state.value = PluginState(busy = true, progress = "正在检查对方是否已安装…")
        scope.launch {
            try {
                val host = owner.host()
                // A completed probe owns a Rust slot. Always release it on a late return.
                withContext(NonCancellable) {
                    val offer = withContext(Dispatchers.IO) { host.prepareSync(key, peer) }
                    if (started == generation) {
                        pending = host
                        state.value = PluginState(offer = offer)
                    } else {
                        host.decideSync(offer.token, false)
                        state.value = PluginState()
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.value = if (started == generation) {
                    PluginState(error = "对方已安装或检查失败，请在对方设备上核对。")
                } else PluginState()
            }
        }
    }

    fun resolve(offer: SyncOffer, send: Boolean) {
        val host = pending ?: return
        pending = null
        if (!send) {
            state.value = packageResult(false) { host.decideSync(offer.token, false) }
            return
        }
        state.value = PluginState(busy = true, progress = sendingPackage)
        scope.launch {
            state.value = withContext(Dispatchers.IO) {
                packageResult(true) { host.decideSync(offer.token, true) }
            }
        }
    }

    fun leave() {
        generation++
        state.value.offer?.let { resolve(it, false) }
    }
}
