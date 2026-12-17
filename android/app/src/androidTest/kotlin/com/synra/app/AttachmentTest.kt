package com.synra.app

import androidx.test.ext.junit.runners.AndroidJUnit4
import com.synra.app.bindings.ExtensionKey
import com.synra.app.bindings.FileOffer
import com.synra.app.bindings.FilePicker
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class AttachmentTest {
    private val key = ExtensionKey("profile", "@acme/test", 1L)
    private val picker = FilePicker("one", 10000uL, 4096uL)
    private val state = MutableStateFlow(PluginState())

    @Test
    fun deferredResultRequiresFreshExplicitConsent() = runBlocking {
        withContext(Dispatchers.Main.immediate) {
            val decisions = mutableListOf<Pair<String, Boolean>>()
            val flow = AttachmentSession(this, key, state) { token, send, _ ->
                decisions.add(token to send)
                state.value = PluginState()
            }
            try {
                flow.start(picker)
                flow.finish(true)
                flow.select(picker.copy(token = "old"), true, false) { error("stale") }
                flow.select(picker, false, true) {
                    FileOffer(picker.token, key.id, "peer", "test", "note.txt", 1uL, 8000uL)
                }
                flow.select(picker, false, false) { error("duplicate") }
                assertTrue(flow.awaitingResult)
                assertTrue(decisions.isEmpty())
                assertTrue(flow.resumePicker())
                withTimeout(5000) { state.first { it.attachment != null } }
                flow.select(picker, true, false) { error("late cancel") }
                assertTrue(decisions.isEmpty())
                flow.finish(true)
                flow.finish(true)
                assertEquals(listOf("one" to true), decisions)
                assertFalse(flow.active)
            } finally {
                flow.clear()
            }
        }
    }

    @Test
    fun cancelAndTimeoutDiscardLateReads() = runBlocking {
        withContext(Dispatchers.Main.immediate) {
            val decisions = mutableListOf<String>()
            val flow = AttachmentSession(this, key, state) { token, send, error ->
                assertFalse(send)
                decisions.add(token)
                state.value = PluginState(error = error)
            }
            try {
                flow.start(picker)
                flow.select(picker, true, false) { error("cancelled") }
                val expired = picker.copy(token = "expired", remainingMs = 50uL)
                flow.start(expired)
                flow.select(expired, true, true) { awaitCancellation() }
                withTimeout(5000) { state.first { it.error != null } }
                flow.select(expired, true, true) { error("expired") }
                assertFalse(flow.active)
                assertEquals(listOf("one", "expired"), decisions)
            } finally {
                flow.clear()
            }
        }
    }
}
