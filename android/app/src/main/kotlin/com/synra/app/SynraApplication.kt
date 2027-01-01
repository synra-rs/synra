package com.synra.app

import android.app.Application
import com.synra.app.bindings.MobileHost
import com.synra.app.bindings.startMobileHost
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
    private var instance: MobileHost? = null

    internal suspend fun host(directory: File = noBackupFilesDir.resolve("profile")): MobileHost = gate.withLock {
        instance ?: startMobileHost(directory.absolutePath)
            .also { instance = it }
    }
}
