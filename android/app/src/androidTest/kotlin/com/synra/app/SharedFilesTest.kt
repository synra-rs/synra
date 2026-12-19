package com.synra.app

import android.content.Intent
import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class SharedFilesTest {
    private val file = Uri.parse("content://org.example.files/documents/1")
    private fun single() = Intent(Intent.ACTION_SEND).setType("image/png")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        .putExtra(Intent.EXTRA_STREAM, file)

    @Test
    fun filesResolveToSynraAndDoNotEnterPackageImport() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val intent = single().setPackage(context.packageName)
        assertEquals(MainActivity::class.java.name, intent.resolveActivity(context.packageManager)?.className)
        val queue = SharedFiles()
        assertTrue(queue.receive(intent))
        assertEquals(file, queue.first?.uri)
        val item = requireNotNull(queue.first)
        queue.consume(item)
        assertNull(queue.first)
        assertFalse(queue.receive(single().setType(PACKAGE_MIME)))
        assertFalse(queue.receive(Intent(Intent.ACTION_VIEW).setData(file)))
    }

    @Test
    fun multipleFilesAreDeduplicatedAndConsumedInOrder() {
        val other = Uri.parse("content://org.example.files/documents/2")
        val intent = Intent(Intent.ACTION_SEND_MULTIPLE).setType("*/*")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            .putParcelableArrayListExtra(Intent.EXTRA_STREAM, arrayListOf(file, other, file))
        val queue = SharedFiles()
        assertTrue(queue.receive(intent))
        assertEquals(2, queue.batch.entries.size)
        val first = requireNotNull(queue.first)
        queue.consume(first)
        queue.consume(first)
        assertEquals(other, queue.first?.uri)
        queue.dismiss()
        assertNull(queue.first)
    }

    @Test
    fun rejectsPathsMissingGrantsAndHistoryReplay() {
        val queue = SharedFiles()
        for (bad in listOf(single().setFlags(0), single().putExtra(Intent.EXTRA_STREAM, Uri.parse("file:///tmp/test")))) {
            assertTrue(queue.receive(bad))
            assertNotNull(queue.batch.problem)
            assertNull(queue.first)
        }
        queue.dismiss()
        queue.receive(single().addFlags(Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY))
        assertNull(queue.first)
    }
}
