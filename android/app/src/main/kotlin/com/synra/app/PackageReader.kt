package com.synra.app

import android.content.ContentResolver
import android.net.Uri
import com.synra.app.bindings.MobileHost
import com.synra.app.bindings.MobileException
import java.io.InputStream
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.ensureActive

enum class PackagePhase(val description: String) {
    READING("正在读取插件包…"),
    CANCELLING("正在取消读取…"),
    CHECKING("正在校验插件包，首次检查可能需要一些时间。"),
}

/** Serialize the transition to native review and a user's cancellation on Main. */
internal class PackageReader(
    private val owner: SynraApplication,
    private val scope: CoroutineScope,
    private val state: MutableStateFlow<PluginState>,
) {
    val external = ExternalPackages()
    private var task: Job? = null

    fun start(uri: Uri, item: ExternalPackage? = null) {
        if (!state.value.canManage || task != null) return
        if (item != null && external.screen.value.entries.firstOrNull() !== item) return
        state.value = PluginState(busy = true, importPhase = PackagePhase.READING)
        task = scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    item?.checkAccess(owner)
                    owner.host().reviewDocument(owner.contentResolver, uri) {
                        withContext(Dispatchers.Main.immediate) {
                            state.value = PluginState(busy = true, importPhase = PackagePhase.CHECKING)
                        }
                    }
                }
                state.value = PluginState()
            } catch (e: CancellationException) {
                state.value = PluginState(notice = "已取消读取")
                throw e
            } catch (e: Exception) {
                val message = when (e) {
                    is MobileException.Package -> "插件包校验失败。更新前请先停用已安装的版本。"
                    is MobileException.TooLarge -> "插件包超过 96 MiB 上限。"
                    is MobileException.Unavailable -> "请先完成当前安装审核。"
                    else -> "无法读取所选文件，请重新选择。"
                }
                state.value = PluginState(error = message)
            } finally {
                item?.let(external::remove)
                task = null
            }
        }
    }

    fun cancel() {
        if (state.value.importPhase != PackagePhase.READING) return
        state.value = PluginState(busy = true, importPhase = PackagePhase.CANCELLING)
        task?.cancel()
    }
}

private suspend fun MobileHost.reviewDocument(resolver: ContentResolver, uri: Uri, checking: suspend () -> Unit) {
    require(uri.scheme == ContentResolver.SCHEME_CONTENT)
    val token = beginPackage()
    try {
        checkNotNull(resolver.openInputStream(uri)).use { readPackage(token, it) }
        currentCoroutineContext().ensureActive()
        checking()
        currentCoroutineContext().ensureActive()
        reviewPackage(token)
    } finally {
        cancelPackage(token)
    }
}

internal suspend fun MobileHost.readPackage(token: String, source: InputStream) {
    source.forEachChunk { appendPackage(token, it) }
}

internal suspend inline fun InputStream.forEachChunk(write: (ByteArray) -> Unit) {
    val buffer = ByteArray(64 * 1024)
    while (true) {
        currentCoroutineContext().ensureActive()
        val size = read(buffer)
        if (size < 0) return
        check(size > 0)
        write(if (size == buffer.size) buffer else buffer.copyOf(size))
    }
}
