package com.synra.app

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class DocumentViewerTest {
    private val context: Context get() = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun onlyTheSelectedSnapshotIsOfferedToTheDefaultViewer() {
        val name = "文件 1.TXT"
        val chunks = listOf("sample".toByteArray(), byteArrayOf()).iterator()
        val file = DocumentViewer.snapshot(context, name, chunks::next)
        try {
            val uri = DocumentViewer.uriFor(context, file, name)
            assertEquals("content", uri.scheme)
            assertEquals("${context.packageName}.viewer", uri.authority)
            assertEquals("sample", context.contentResolver.openInputStream(uri)!!.bufferedReader().use { it.readText() })
            val intents = mutableListOf<Intent>()
            DocumentViewer.view(uri, name) { intents.add(it) }
            val request = intents.single()
            assertEquals(Intent.ACTION_VIEW, request.action)
            assertEquals("text/plain", request.type)
            assertEquals(uri, request.data)
            assertEquals(Intent.FLAG_GRANT_READ_URI_PERMISSION, request.flags)
            val outside = File(context.cacheDir, "unrelated.txt")
            assertTrue(runCatching { DocumentViewer.uriFor(context, outside, name) }.isFailure)
        } finally {
            file.delete()
        }
    }

    @Test
    fun unknownTypeAndMissingHandlerUseTheSystemChooser() {
        val uri = Uri.parse("content://example/1")
        for (name in listOf("no-extension", "photo.png")) {
            val launched = mutableListOf<Intent>()
            DocumentViewer.view(uri, name) {
                launched.add(it)
                if (it.action == Intent.ACTION_VIEW) throw ActivityNotFoundException()
            }
            assertEquals(if (name == "photo.png") 2 else 1, launched.size)
            val chooser = launched.last()
            assertEquals(Intent.ACTION_CHOOSER, chooser.action)
            @Suppress("DEPRECATION")
            val request = chooser.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)!!
            assertEquals("*/*", request.type)
            assertEquals(uri, request.data)
            assertEquals(Intent.FLAG_GRANT_READ_URI_PERMISSION, request.flags)
        }
    }

    @Test
    fun revokedReadLeavesNoPartialSnapshot() {
        val folder = context.cacheDir.resolve("viewer")
        val before = folder.list().orEmpty().toSet()
        var first = true
        val result = runCatching {
            DocumentViewer.snapshot(context, "revoked.txt") {
                check(first)
                first = false
                byteArrayOf(1)
            }
        }
        assertTrue(result.isFailure)
        assertEquals(before, folder.list().orEmpty().toSet())
    }
}
