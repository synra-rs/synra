package com.synra.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import java.io.ByteArrayInputStream
import java.io.InputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class DocumentReaderTest {
    @Test
    fun cancellationSignalsBlockedOpenAndClosesLateStream() = runBlocking {
        val started = CompletableDeferred<Unit>()
        val cancelled = CountDownLatch(1)
        val closed = AtomicInteger()
        val job = launch(Dispatchers.IO) {
            readProvider({ signal ->
                signal.setOnCancelListener { cancelled.countDown() }
                started.complete(Unit)
                check(cancelled.await(8, TimeUnit.SECONDS))
                object : ByteArrayInputStream(byteArrayOf(1)) {
                    override fun close() { closed.incrementAndGet() }
                }
            }) { error("Cancellation must prevent consumption") }
        }
        withTimeout(5000) {
            started.await()
            job.cancelAndJoin()
        }
        assertEquals(0L, cancelled.count)
        assertEquals(1, closed.get())
    }

    @Test
    fun blockedReadClosesOnceAndCannotAppendAfterCancellation() = runBlocking {
        val reading = CompletableDeferred<Unit>()
        val closed = CountDownLatch(1)
        val calls = AtomicInteger()
        val appends = AtomicInteger()
        val job = launch(Dispatchers.IO) {
            readProvider({
                object : InputStream() {
                    override fun read(): Int = error("unexpected unbuffered read")
                    override fun read(buffer: ByteArray): Int {
                        reading.complete(Unit)
                        check(closed.await(8, TimeUnit.SECONDS))
                        return 1
                    }
                    override fun close() {
                        calls.incrementAndGet()
                        closed.countDown()
                    }
                }
            }) { input -> input.forEachChunk { appends.incrementAndGet() } }
        }
        withTimeout(5000) {
            reading.await()
            job.cancelAndJoin()
        }
        assertEquals(1, calls.get())
        assertEquals(0, appends.get())
    }

    @Test
    fun normalEndDoesNotSignalCancellation() = runBlocking {
        val chunks = mutableListOf<Int>()
        val cancellations = AtomicInteger()
        readProvider({ signal ->
            signal.setOnCancelListener { cancellations.incrementAndGet() }
            ByteArrayInputStream(ByteArray(65539))
        }) { input -> input.forEachChunk { chunks.add(it.size) } }
        assertEquals(listOf(65536, 3), chunks)
        assertTrue(cancellations.get() == 0)
    }
}
