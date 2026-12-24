package ke.co.kavangi.dannex

import android.content.Context
import android.provider.DocumentsContract
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.downloads.move
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * On the phone: a finished download's file moved to another folder (the row pointing there, a
 * name already taken numbered on, a file that is gone left alone). Folders of the app's own,
 * removed at the end.
 */
@RunWith(AndroidJUnit4::class)
class MoveOnPhoneTest {
    private val context: Context = ApplicationProvider.getApplicationContext()
    private val g get() = context.graph
    private val root = File(context.getExternalFilesDir(null), "ddm-test-move")
    private val from = File(root, "from").apply { mkdirs() }
    private val to = File(root, "to").apply { mkdirs() }
    private val ids = mutableListOf<Long>()

    /** The folder [dir] as Android's picker gives it (a document tree on the phone's storage). */
    private fun treeOf(dir: File): String {
        val rel = dir.path.removePrefix(android.os.Environment.getExternalStorageDirectory().path).trimStart('/')
        return DocumentsContract.buildTreeDocumentUri("com.android.externalstorage.documents", "primary:$rel").toString()
    }

    private fun finished(name: String, bytes: ByteArray?): Long = runBlocking {
        bytes?.let { File(from, name).writeBytes(it) }
        g.db.downloads().insert(
            DownloadEntity(
                url = "https://example.org/$name", fileName = name, dir = from.path, size = bytes?.size?.toLong() ?: 10,
                done = bytes?.size?.toLong() ?: 10, state = DownloadState.DONE, finishedAt = System.currentTimeMillis(),
            ),
        ).also { ids += it }
    }

    @After
    fun clean() = runBlocking {
        ids.forEach { g.db.downloads().delete(it) }
        root.deleteRecursively()
        Unit
    }

    @Test
    fun a_finished_file_moves_and_its_row_follows() = runBlocking {
        val bytes = ByteArray(300_000) { (it % 251).toByte() }
        val id = finished("move-me.bin", bytes)
        assertNull(g.downloads.move(id, treeOf(to)))
        val row = g.db.downloads().get(id)!!
        assertEquals(to.canonicalPath, File(row.dir).canonicalPath)
        assertNull(row.treeUri)
        assertNotNull(row.contentUri)
        assertArrayEquals(bytes, File(to, row.fileName).readBytes())
        assertFalse("the old copy is gone", File(from, "move-me.bin").exists())
    }

    @Test
    fun a_name_taken_there_is_numbered_on() = runBlocking {
        File(to, "clash.bin").writeBytes(byteArrayOf(1, 2, 3))
        val id = finished("clash.bin", ByteArray(1000) { 7 })
        assertNull(g.downloads.move(id, treeOf(to)))
        val row = g.db.downloads().get(id)!!
        assertEquals("clash (1).bin", row.fileName)
        assertArrayEquals("the file there is untouched", byteArrayOf(1, 2, 3), File(to, "clash.bin").readBytes())
        assertEquals(1000L, File(to, "clash (1).bin").length())
    }

    @Test
    fun a_file_that_is_gone_stays_listed_where_it_was() = runBlocking {
        val id = finished("gone.bin", null)
        val before = g.db.downloads().get(id)!!
        assertEquals(Storage.NotMoved.FAILED, g.downloads.move(id, treeOf(to)))
        assertEquals(before, g.db.downloads().get(id))
        assertTrue(to.list().isNullOrEmpty())
    }
}
