package com.synra.app

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.synra.app.bindings.DeviceAction
import com.synra.app.bindings.Home
import com.synra.app.bindings.PluginCatalog
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class ScreenState(
    val home: Home? = null,
    val catalog: PluginCatalog? = null,
    val error: String? = null,
    val sending: Boolean = false,
)

class HomeViewModel(app: Application) : AndroidViewModel(app) {
    private val owner = getApplication<SynraApplication>()
    private val state = MutableStateFlow(ScreenState())
    val screen = state.asStateFlow()
    private var watch: Job? = null

    fun connect() {
        if (watch?.isActive == true) return
        state.value = ScreenState()
        watch = viewModelScope.launch(Dispatchers.IO) {
            try {
                val host = owner.host()
                val feed = host.subscribe()
                var catalog: PluginCatalog? = null
                try {
                    while (true) {
                        val next = feed.nextSnapshot() ?: break
                        if (catalog == null || catalog.revision < next.libraryRevision) {
                            catalog = host.library()
                        }
                        state.update { old ->
                            val last = old.home
                            if (last == null || last.epoch != next.epoch || last.revision < next.revision) {
                                old.copy(home = next, catalog = catalog)
                            } else old
                        }
                    }
                } finally {
                    feed.cancel()
                    feed.close()
                }
                state.value = ScreenState(error = "设备服务已停止")
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.value = ScreenState(error = "无法启动设备服务，请检查网络或稍后重试")
            } catch (_: LinkageError) {
                state.value = ScreenState(error = "原生库加载失败，请检查安装包")
            }
        }
    }

    fun send(action: DeviceAction, id: String) {
        val current = state.value
        val epoch = current.home?.epoch ?: return
        if (current.sending) return
        state.update { it.copy(sending = true, error = null) }
        viewModelScope.launch(Dispatchers.IO) {
            try {
                owner.host().deviceAction(epoch, action, id)
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.update { it.copy(error = "操作未完成，请核对当前设备和配对请求") }
            } finally {
                state.update { it.copy(sending = false) }
            }
        }
    }
}
