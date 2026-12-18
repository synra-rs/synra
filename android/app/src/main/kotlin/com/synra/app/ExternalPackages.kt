package com.synra.app

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Process
import androidx.core.content.IntentCompat
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

private const val MIME = "application/x-synra"
private const val LIMIT = 8
private val authority = Regex("[A-Za-z0-9_][A-Za-z0-9_.-]{0,254}")

/** Keep only the temporary content reference. Never render or log the path. */
internal class ExternalPackage(val uri: Uri, private val resolveMime: Boolean) {
    fun checkAccess(context: Context) {
        val grant = context.checkUriPermission(
            uri, Process.myPid(), Process.myUid(), Intent.FLAG_GRANT_READ_URI_PERMISSION,
        )
        if (grant != PackageManager.PERMISSION_GRANTED) throw SecurityException()
        val provider = context.packageManager.resolveContentProvider(uri.authority!!, 0)
        if (provider == null || provider.applicationInfo.uid == Process.myUid()) throw SecurityException()
        if (resolveMime && context.contentResolver.getType(uri) != MIME) throw SecurityException()
    }
}

internal data class ExternalBatch(
    val entries: List<ExternalPackage> = emptyList(),
    val problem: String? = null,
)

internal class ExternalPackages {
    private val pending = MutableStateFlow(ExternalBatch())
    val screen = pending.asStateFlow()

    fun receive(intent: Intent) {
        if (intent.action !in setOf(Intent.ACTION_VIEW, Intent.ACTION_SEND, Intent.ACTION_SEND_MULTIPLE) ||
            intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return
        val uris = try {
            parse(intent)
        } catch (_: RuntimeException) {
            // Includes malformed parcelables from an explicit launch.
            pending.update { it.copy(problem = "无法打开外部插件包，请从文件选择器导入。") }
            return
        }
        pending.update { old ->
            val added = uris.filter { uri -> old.entries.none { it.uri == uri } }
            when {
                old.entries.size + added.size > LIMIT ->
                    old.copy(problem = "最多暂存 $LIMIT 个待导入项，本次分享未加入。")
                added.isEmpty() -> old
                else -> ExternalBatch(old.entries + added.map { ExternalPackage(it, intent.type == null) })
            }
        }
    }

    fun ignore(batch: ExternalBatch) {
        pending.update { if (it === batch) ExternalBatch() else it }
    }

    fun remove(item: ExternalPackage) {
        pending.update {
            if (it.entries.firstOrNull() === item) it.copy(entries = it.entries.drop(1)) else it
        }
    }

    private fun parse(intent: Intent): List<Uri> {
        require(intent.type == MIME || (intent.action == Intent.ACTION_VIEW && intent.type == null))
        require(intent.flags and Intent.FLAG_GRANT_READ_URI_PERMISSION != 0)
        val clips = intent.clipData?.let { data ->
            require(data.itemCount in 1..LIMIT)
            List(data.itemCount) { index -> requireNotNull(data.getItemAt(index).uri) }
        }
        val streams = when {
            intent.action == Intent.ACTION_VIEW -> {
                require(!intent.hasExtra(Intent.EXTRA_STREAM))
                listOf(requireNotNull(intent.data))
            }
            intent.data != null -> error("Unexpected data")
            !intent.hasExtra(Intent.EXTRA_STREAM) -> requireNotNull(clips)
            intent.action == Intent.ACTION_SEND_MULTIPLE ->
                requireNotNull(IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri::class.java))
            else -> listOf(requireNotNull(IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)))
        }
        require(streams.size in 1..LIMIT && (intent.action == Intent.ACTION_SEND_MULTIPLE || streams.size == 1))
        require(clips == null || clips == streams)
        for (uri in streams) {
            require(uri.toString().length <= 4096 && uri.scheme == ContentResolver.SCHEME_CONTENT)
            require(authority.matches(uri.encodedAuthority.orEmpty()))
        }
        return streams.distinct()
    }
}
