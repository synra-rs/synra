package com.synra.app

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.synra.app.bindings.*
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class PluginState(
    val busy: Boolean = false,
    val progress: String? = null,
    val importPhase: PackagePhase? = null,
    val error: String? = null,
    val notice: String? = null,
    val offer: SyncOffer? = null,
    val export: ExportRequest? = null,
    val picker: FilePicker? = null,
    val attachment: FileOffer? = null,
    val opened: ExtensionKey? = null,
    val tree: PanelTree? = null,
    val keys: PublisherView? = null,
    val audit: AuditView? = null,
    val retention: RetentionEdit? = null,
) {
    val canManage get() = !busy && offer == null && opened == null && audit == null && retention == null && keys == null
}

class PluginViewModel(app: Application) : AndroidViewModel(app) {
    private val owner = getApplication<SynraApplication>()
    private val state = MutableStateFlow(PluginState())
    val screen = state.asStateFlow()
    private var page: PanelSession? = null
    private var foreground = false
    internal val shared = SharedFiles()
    internal val reader = PackageReader(owner, viewModelScope, state)
    internal val external get() = reader.external
    internal val publishers = PublisherController(owner, viewModelScope, state) { foreground && page == null }
    internal val audit = AuditController(owner, viewModelScope, state) { foreground && page == null }
    private val sync = PackageSender(owner, viewModelScope, state)

    fun importPackage(uri: Uri) {
        if (page == null) reader.start(uri)
    }

    internal fun readExternal(item: ExternalPackage) {
        if (foreground && page == null) reader.start(item.uri, item)
    }

    fun decide(review: Review, install: Boolean) = command {
        decideInstall(review.token, install)
    }

    fun change(plugin: Extension, action: ExtensionAction) {
        val message = if (action == ExtensionAction.Enable) "正在启动插件…" else null
        command(message) { manage(plugin.key, action) }
    }

    fun prepare(key: ExtensionKey, device: Device) {
        if (foreground && page == null && state.value.canManage) sync.prepare(key, device.id)
    }

    internal fun sendProblem(token: String): SendProblem? {
        val current = page
        return if (current == null) sync.problem(token) else current.problem(token)
    }

    fun resolve(offer: SyncOffer, send: Boolean) {
        if (state.value.offer?.token != offer.token || (send && !foreground)) return
        val current = page
        if (current == null) sync.resolve(offer, send) else current.resolve(offer, send)
    }

    fun leaveLibrary() {
        sync.leave()
    }

    private fun command(message: String? = null, run: suspend MobileHost.() -> Unit) {
        if (!state.value.canManage || page != null) return
        state.value = PluginState(busy = true, progress = message)
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) { owner.host().run() }
                state.value = PluginState()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                val message = when (e) {
                    is MobileException.Package -> "插件包校验失败。更新前请先停用已安装的版本。"
                    is MobileException.TooLarge -> "插件包超过 96 MiB 上限。"
                    is MobileException.Stale -> "插件状态已改变，请重新核对。"
                    is java.io.IOException, is SecurityException -> "无法读取所选文件，请重新选择。"
                    else -> "操作未完成，请核对插件状态和权限。"
                }
                state.value = PluginState(error = message)
            }
        }
    }

    var openedFromHome = false
        private set

    fun open(plugin: Extension, fromHome: Boolean = false) {
        if (!foreground || !state.value.canManage || page != null) return
        val session = PanelSession(viewModelScope, plugin.key, state, PanelClipboard(owner), ::closePanel)
        openedFromHome = fromHome
        page = session
        session.open { owner.host().openPanel(plugin.key) }
    }

    fun touchOffer(token: String, node: UInt) = page?.touchOffer(token, node)

    fun submit(token: String, node: UInt, value: String?) {
        page?.submit(token, node, value)
    }

    internal fun sendShared(token: String, node: UInt, item: ExternalPackage) {
        if (!foreground || state.value.opened == null || shared.first !== item) return
        page?.share(token, node, item, owner) { shared.consume(item) }
    }

    fun exported(request: ExportRequest, uri: Uri?) {
        page?.exported(request, uri, owner.contentResolver)
    }

    fun selected(picker: FilePicker, uri: Uri?) {
        page?.selected(picker, uri, owner.contentResolver)
    }

    fun decideFile(offer: FileOffer, send: Boolean) {
        if (foreground) page?.decideFile(offer, send)
    }

    fun hide() {
        foreground = false
        publishers.cancel()
        audit.cancelConfirmation()
        sync.leave()
        page?.hide()
    }

    fun resume() {
        if (foreground) return
        foreground = true
        page?.resume()
    }

    fun closePanel(error: String? = null) {
        page?.dispose()
        page = null
        openedFromHome = false
        state.value = PluginState(error = error)
    }

    override fun onCleared() {
        sync.leave()
        page?.dispose()
    }
}
