package com.synra.app

import android.app.Application
import com.synra.app.bindings.MobileHost
import com.synra.app.bindings.startMobileHost
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** The process owns the host. Rotation and navigation only replace subscriptions. */
class SynraApplication : Application() {
    private val gate = Mutex()
    private var instance: MobileHost? = null

    internal suspend fun host(): MobileHost = gate.withLock {
        instance ?: startMobileHost(noBackupFilesDir.resolve("profile").absolutePath)
            .also { instance = it }
    }
}
