package com.synra.app

import android.app.Application
import android.os.SystemClock
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.synra.app.bindings.Applied
import com.synra.app.bindings.Device
import com.synra.app.bindings.DeviceAction
import com.synra.app.bindings.Home
import com.synra.app.bindings.MobileHost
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
    val deliveredAt: Long = SystemClock.elapsedRealtime(),
    val catalog: PluginCatalog? = null,
    val error: String? = null,
    val sending: Boolean = false,
    val nameEdit: DeviceNameEdit? = null,
)

class HomeViewModel(app: Application) : AndroidViewModel(app) {
    private val owner = getApplication<SynraApplication>()
    private val state = MutableStateFlow(ScreenState())
    val screen = state.asStateFlow()
    internal val links = DeviceLinks()
    private val alerts = RequestAlerts(app, MainActivity::class.java, R.drawable.ic_folder)
    private var foreground = true

    @Synchronized
    fun showing(visible: Boolean) {
        foreground = visible
        updateAlert()
    }

    @Synchronized
    private fun updateAlert() {
        alerts.update(if (foreground) null else state.value.home?.prompt)
    }

    private var watch: Job? = null

    fun connect() {
        if (watch?.isActive == true) return
        state.value = ScreenState()
        watch = viewModelScope.launch(Dispatchers.IO) {
            try {
                val host = owner.host()
                val feed = host.subscribe()
                try {
                    while (true) {
                        val screen = state.value
                        val previous = screen.home
                        val cursor = if (previous != null && screen.catalog != null) {
                            Applied(previous.epoch, previous.revision, screen.catalog.revision)
                        } else null
                        val delivery = feed.nextUpdate(cursor) ?: break
                        val update = delivery.home
                        val next = if (update.devicesUnchanged) {
                            update.copy(devices = checkNotNull(previous).devices, devicesUnchanged = false)
                        } else update
                        val catalog = delivery.catalog ?: checkNotNull(screen.catalog)
                        state.update { old ->
                            val last = old.home
                            if (last == null || last.epoch != next.epoch || last.revision < next.revision) {
                                old.copy(
                                    home = next,
                                    deliveredAt = SystemClock.elapsedRealtime(),
                                    catalog = catalog,
                                    nameEdit = old.nameEdit?.onSnapshot(next),
                                )
                            } else old
                        }
                        updateAlert()
                    }
                } finally {
                    alerts.update(null)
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

    fun send(epoch: String, action: DeviceAction, id: String) =
        command(epoch, "操作未完成，请核对当前设备和配对请求") { deviceAction(epoch, action, id) }

    fun removeDevice(epoch: String, device: Device) =
        command(epoch, "操作未完成，请重新核对设备名称和配对状态") {
            removeRelationship(epoch, device)
        }

    fun clearHistory(epoch: String, reviewed: List<Device>) =
        command(epoch, "未能清空曾见记录，请核对设备列表后重试") {
            clearSeenHistory(epoch, reviewed)
        }

    fun retryDevices(epoch: String) =
        command(epoch, "设备资料读取失败，请稍后重试") { this.retryDevices(epoch) }

    fun scan(epoch: String, request: String?) {
        val message = if (request == null) "无法启动扫描，请稍后重试" else "本轮扫描已结束或已变化"
        command(epoch, message) {
            if (request == null) startScan(epoch) else cancelScan(epoch, request)
        }
    }

    private fun command(epoch: String, failure: String, action: MobileHost.() -> Unit) {
        val current = state.value
        if (current.home?.epoch != epoch || current.sending) return
        state.update { it.copy(sending = true, error = null) }
        viewModelScope.launch(Dispatchers.IO) {
            try {
                owner.host().action()
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                updateSession(epoch) { it.copy(error = failure) }
            } finally {
                updateSession(epoch) { it.copy(sending = false) }
            }
        }
    }

    private fun updateSession(epoch: String, change: (ScreenState) -> ScreenState) {
        state.update { if (it.home?.epoch == epoch) change(it) else it }
    }

    fun editName(home: Home) {
        updateSession(home.epoch) {
            if (it.nameEdit == null && it.home?.localName == home.localName) {
                it.copy(nameEdit = DeviceNameEdit(home), error = null)
            } else it
        }
    }

    fun updateName(edit: DeviceNameEdit, next: DeviceNameEdit?) {
        state.update {
            if (it.nameEdit === edit && !edit.saving) it.copy(nameEdit = next) else it
        }
    }

    fun saveName(edit: DeviceNameEdit) {
        val current = state.value
        if (current.nameEdit !== edit || !edit.canSave || current.home?.localName != edit.baseline) return
        val saving = edit.copy(saving = true)
        state.update { if (it.nameEdit === edit) it.copy(nameEdit = saving) else it }
        if (state.value.nameEdit !== saving) return
        viewModelScope.launch(Dispatchers.IO) {
            try {
                owner.host().renameDevice(edit.epoch, edit.baseline, edit.input.text)
                updateSession(edit.epoch) { it.copy(nameEdit = null, error = null) }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                updateSession(edit.epoch) { it.copy(nameEdit = edit.copy(failed = true)) }
            }
        }
    }
}
