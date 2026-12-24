package com.synra.app

import android.app.Application
import android.content.ContentResolver
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.synra.app.bindings.*
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

data class InboxState(
    val saved: List<SavedFile> = emptyList(),
    val loading: Boolean = false,
    val busy: Boolean = false,
    val deciding: Boolean = false,
    val failedRequest: String? = null,
    val message: String? = null,
    val earlier: Boolean = false,
    val more: Boolean = false,
)

class InboxViewModel(app: Application) : AndroidViewModel(app) {
    private val owner = getApplication<SynraApplication>()
    private val state = MutableStateFlow(InboxState())
    val screen = state.asStateFlow()
    private var fetch: Job? = null
    private var cursors = emptyList<String>()

    fun load(epoch: String) = fetchPage(epoch, emptyList())

    fun previous(epoch: String) {
        if (cursors.isNotEmpty()) fetchPage(epoch, cursors.dropLast(1))
    }

    fun next(epoch: String) {
        val page = state.value
        if (page.more && !page.loading) {
            page.saved.lastOrNull()?.let { fetchPage(epoch, cursors + it.id) }
        }
    }

    private fun fetchPage(epoch: String, target: List<String>) {
        fetch?.cancel()
        state.update { it.copy(loading = true, message = null) }
        fetch = viewModelScope.launch {
            try {
                val page = withContext(Dispatchers.IO) { owner.host().savedFiles(epoch, target.lastOrNull()) }
                cursors = target
                state.update {
                    it.copy(saved = page.files, earlier = target.isNotEmpty(), more = page.more)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.update { it.copy(message = "无法读取收件箱，请刷新。") }
            } finally {
                if (isActive) state.update { it.copy(loading = false) }
            }
        }
    }

    fun decide(epoch: String, row: IncomingTransfer, action: ReceiveAction) {
        if (state.value.deciding) return
        state.update { it.copy(deciding = true, failedRequest = null) }
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val host = owner.host()
                    if (row.packageOffer) host.incomingPackage(epoch, row.token, action)
                    else host.incomingFile(epoch, row.token, action)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.update { it.copy(failedRequest = row.token) }
            } finally {
                state.update { it.copy(deciding = false) }
            }
        }
    }

    fun remove(epoch: String, file: SavedFile) = command {
        removeSavedFile(epoch, file.id)
        withContext(Dispatchers.Main) { load(epoch) }
        "已删除 Synra 中的副本。"
    }

    fun save(epoch: String, id: String, uri: Uri) = command {
        require(uri.scheme == ContentResolver.SCHEME_CONTENT)
        val reader = openSavedFile(epoch, id)
        try {
            checkNotNull(owner.contentResolver.openOutputStream(uri, "wt")).use { output ->
                while (true) {
                    currentCoroutineContext().ensureActive()
                    val chunk = reader.nextChunk()
                    if (chunk.isEmpty()) break
                    output.write(chunk)
                }
            }
        } finally {
            reader.close()
        }
        "已另存到所选位置。"
    }

    private fun command(action: suspend MobileHost.() -> String?) {
        if (state.value.busy) return
        state.update { it.copy(busy = true, message = null) }
        viewModelScope.launch {
            try {
                val result = withContext(Dispatchers.IO) { owner.host().action() }
                state.update { it.copy(message = result) }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.update { it.copy(message = "操作未完成，请核对请求、文件或存储空间。") }
            } finally {
                state.update { it.copy(busy = false) }
            }
        }
    }
}
