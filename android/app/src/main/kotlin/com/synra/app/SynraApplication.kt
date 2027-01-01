package com.synra.app

import android.app.Application
import com.synra.app.bindings.MobileHost
import com.synra.app.bindings.startLocalizedHost
import java.io.File
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** The process owns the host. Rotation and navigation only replace subscriptions. */
class SynraApplication : Application() {
    // The AccessKit adapter lives across surface changes. This plain leaf retains no Activity.
    val accessibilityHost by lazy { android.view.View(this) }
    internal val alerts = RequestObserver()
    internal val touch = TouchBridge()
    private val gate = Mutex()
    @Volatile private var instance: MobileHost? = null

    internal fun usesChinese(): Boolean {
        val code = instance?.languageCode()
        if (code != null) return code == "zh-CN"
        val locales = resources.configuration.locales
        return (0 until locales.size()).map { locales[it].language }.firstOrNull { it == "zh" || it == "en" } == "zh"
    }

    internal suspend fun host(directory: File = noBackupFilesDir.resolve("profile")): MobileHost = gate.withLock {
        instance ?: startLocalizedHost(directory.absolutePath, resources.configuration.locales.toLanguageTags())
            .also { instance = it }
    }
}

internal fun android.content.Context.label(chinese: String, english: String): String {
    val app = applicationContext as? SynraApplication
    return if (app?.usesChinese() ?: (resources.configuration.locales[0].language == "zh")) chinese else english
}
