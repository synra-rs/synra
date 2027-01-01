package com.synra.app

import android.app.Application
import com.synra.app.bindings.MobileHost
import com.synra.app.bindings.startMobileHost
import java.io.File
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** The process owns the host. Rotation and navigation only replace subscriptions. */
open class SynraApplication : Application() {
    private val gate = Mutex()
    private var instance: MobileHost? = null

    internal suspend fun host(directory: File = noBackupFilesDir.resolve("profile")): MobileHost = gate.withLock {
        instance ?: startMobileHost(directory.absolutePath)
            .also { instance = it }
    }

    /** Call only after all activity owners have been destroyed. */
    internal suspend fun releaseHost() = gate.withLock {
        val host = instance ?: return@withLock
        instance = null
        try {
            host.shutdown()
        } finally {
            host.close()
        }
    }
}
