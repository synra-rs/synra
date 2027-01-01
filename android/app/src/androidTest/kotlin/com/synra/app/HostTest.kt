package com.synra.app

import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.synra.app.bindings.MobileException
import com.synra.app.bindings.startIsolatedHost
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class HostTest {
    private val app = InstrumentationRegistry.getInstrumentation()
        .targetContext.applicationContext as SynraApplication

    @Test
    fun nativeLifecycle() = runBlocking {
        val path = app.cacheDir.resolve("ffi-lifecycle").absolutePath
        val host = startIsolatedHost(path)
        val initial = host.snapshot()
        try {
            assertTrue(initial.localId.isNotEmpty())
            assertThrows(MobileException.InUse::class.java) { startIsolatedHost(path) }
            val feed = host.subscribe()
            try {
                assertEquals(initial.epoch, withTimeout(5000) { feed.nextSnapshot() }?.epoch)
                val waiting = async {
                    while (feed.nextSnapshot() != null) {
                        // An installation or discovery can publish during startup.
                    }
                }
                kotlinx.coroutines.yield()
                feed.cancel()
                feed.cancel()
                withTimeout(5000) { waiting.await() }
            } finally {
                feed.close()
            }
        } finally {
            host.shutdown()
            host.shutdown()
            host.close()
        }
        val reopened = startIsolatedHost(path)
        try {
            val next = reopened.snapshot()
            assertEquals(initial.localId, next.localId)
            assertNotEquals(initial.epoch, next.epoch)
        } finally {
            reopened.shutdown()
            reopened.close()
        }
    }

    @Test
    fun recreationKeepsTheProcessHost() {
        // Own a separate profile even when the preview already has enabled plugins.
        val first = runBlocking { app.host(app.cacheDir.resolve("ffi-recreation")).snapshot() }
        ActivityScenario.launch(MainActivity::class.java).use { activity ->
            repeat(20) {
                activity.moveToState(androidx.lifecycle.Lifecycle.State.CREATED)
                activity.moveToState(androidx.lifecycle.Lifecycle.State.RESUMED)
                activity.recreate()
                val snapshot = runBlocking { app.host().snapshot() }
                assertEquals(first.epoch, snapshot.epoch)
                assertEquals(first.localId, snapshot.localId)
            }
            val second = runBlocking { app.host().snapshot() }
            assertEquals(first.localId, second.localId)
            assertEquals(first.epoch, second.epoch)
        }
    }
}
