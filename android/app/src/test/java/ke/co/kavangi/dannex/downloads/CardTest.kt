package ke.co.kavangi.dannex.downloads

import android.content.ComponentName
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ProviderInfo
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.data.DownloadEntity
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File
import java.nio.ByteBuffer

/** A folder picked on a memory card: what DDM asks for stays inside what the person allowed. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class CardTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val tree = DocumentsContract.buildTreeDocumentUri(AUTHORITY, "1234-5678:Films")
    private lateinit var card: Card

    @Before
    fun insert() {
        val info = ProviderInfo().apply {
            authority = AUTHORITY
            packageName = "com.android.externalstorage"
            name = Card::class.java.name
            applicationInfo = android.content.pm.ApplicationInfo().apply { packageName = "com.android.externalstorage" }
            exported = true
            grantUriPermissions = true
        }
        card = Robolectric.buildContentProvider(Card::class.java).create(info).get()
        card.root = tmp.newFolder()
        File(card.root, "Films").mkdirs()
        shadowOf(context.packageManager).apply {
            addOrUpdateProvider(info)
            addIntentFilterForProvider(ComponentName(info.packageName, info.name), IntentFilter(DocumentsContract.PROVIDER_INTERFACE))
        }
        context.contentResolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
    }

    private fun item(folder: Storage.Folder, name: String) =
        DownloadEntity(url = "https://example.org/a", fileName = name, dir = folder.dir.path, treeUri = folder.treeUri)

    @Test
    fun a_folder_inside_the_picked_one_stays_under_its_permission() = runBlocking {
        val storage = Storage(context)
        val folder = storage.folderAt(tree.toString(), "Trips/2024")
        assertTrue("${folder.treeUri}", folder.treeUri!!.startsWith("$tree/document/"))
        assertTrue(File(card.root, "Films/Trips/2024").isDirectory)
        assertEquals("found again, not made twice", folder.treeUri, storage.folderAt(tree.toString(), "Trips/2024").treeUri)

        val (item, part) = storage.openPart(item(folder, "lake.jpg"), fresh = true)
        part.channel.write(ByteBuffer.wrap(byteArrayOf(1, 2, 3)), 0)
        part.close()
        assertTrue(storage.partExists(item))
        assertTrue(storage.reachable(item))
        val saved = storage.finish(item, emptySet())
        assertEquals("lake.jpg", saved.name)
        assertArrayEquals(byteArrayOf(1, 2, 3), File(card.root, "Films/Trips/2024/lake.jpg").readBytes())
        assertTrue(storage.taken(folder, "lake.jpg"))
        assertFalse(storage.taken(folder, "hill.jpg"))

        // Android refuses every address that doesn't begin with the picked folder's.
        assertEquals(emptyList<Uri>(), card.asked.filterNot { it.toString().startsWith(tree.toString()) })
    }

    @Test
    fun a_file_too_large_for_the_card_is_said_before_it_starts() {
        val storage = Storage(context, mounts = { "/dev/block/vold/public:179,1 /mnt/media_rw/1234-5678 vfat rw 0 0" })
        val folder = storage.folderAt(tree.toString())
        val (item, part) = storage.openPart(item(folder, "film.mkv"), fresh = true)
        part.use {
            assertTrue(assertThrows(DownloadFiles.NoRoom::class.java) { storage.reserve(item, it, 1L shl 32, 0) }.tooBig)
        }
        assertTrue(storage.inOrder(item))
        assertFalse("the phone's own storage", storage.inOrder(item.copy(treeUri = null)))
    }

    @Test
    fun the_cards_format_is_read_from_the_list_of_disks() {
        val mounts = """
            /dev/block/dm-8 /data f2fs rw,nosuid 0 0
            /dev/fuse /storage/emulated fuse rw 0 0
            /dev/fuse /storage/1234-5678 fuse rw 0 0
            /dev/block/vold/public:179,1 /mnt/media_rw/1234-5678 vfat rw,dirsync 0 0
            /dev/block/vold/public:8,1 /mnt/media_rw/ABCD-EF01 exfat rw 0 0
        """.trimIndent()
        assertEquals("vfat", Cards.format(mounts, "1234-5678"))
        assertEquals("exfat", Cards.format(mounts, "abcd-ef01"))
        assertNull(Cards.format(mounts, "9999-0000"))
        assertNull(Cards.format("", "1234-5678"))

        assertTrue(Cards.tooBig(1L shl 32, "vfat"))
        assertFalse("the largest FAT32 holds", Cards.tooBig((1L shl 32) - 1, "vfat"))
        assertFalse(Cards.tooBig(1L shl 40, "exfat"))
        assertFalse("not told: tried on the card itself", Cards.tooBig(1L shl 40, null))
    }

    @Test
    fun a_card_is_told_from_the_phone_and_from_other_apps() {
        assertEquals("1234-5678", Cards.volume(tree))
        assertNull(Cards.volume(DocumentsContract.buildTreeDocumentUri(AUTHORITY, "primary:Download/Films")))
        assertNull(Cards.volume(DocumentsContract.buildTreeDocumentUri(AUTHORITY, "home:Films")))
        assertNull(Cards.volume(DocumentsContract.buildTreeDocumentUri("org.example.cloud.documents", "acc=1:Films")))
    }

    /** A memory card as Android's storage app shows it, kept in [root]; every address it is asked for is noted. */
    class Card : ContentProvider() {
        lateinit var root: File
        val asked = mutableListOf<Uri>()

        private fun file(id: String) = File(root, id.substringAfter(':'))
        private fun id(f: File) = "1234-5678:" + f.relativeTo(root).invariantSeparatorsPath

        override fun onCreate() = true

        override fun query(uri: Uri, projection: Array<out String>?, selection: String?, args: Array<out String>?, order: String?): Cursor {
            asked += uri
            val f = file(DocumentsContract.getDocumentId(uri))
            val files = if (uri.lastPathSegment == "children") f.listFiles().orEmpty().toList() else listOf(f).filter { it.exists() }
            val cols = projection ?: arrayOf(Document.COLUMN_DOCUMENT_ID)
            return MatrixCursor(cols).apply {
                for (x in files) {
                    addRow(
                        cols.map {
                            when (it) {
                                Document.COLUMN_DOCUMENT_ID -> id(x)
                                Document.COLUMN_DISPLAY_NAME -> x.name
                                Document.COLUMN_MIME_TYPE -> if (x.isDirectory) Document.MIME_TYPE_DIR else "application/octet-stream"
                                Document.COLUMN_FLAGS -> Document.FLAG_DIR_SUPPORTS_CREATE or Document.FLAG_SUPPORTS_WRITE
                                else -> null
                            }
                        },
                    )
                }
            }
        }

        @Suppress("DEPRECATION")
        override fun call(method: String, arg: String?, extras: Bundle?): Bundle {
            val uri = extras!!.getParcelable<Uri>("uri")!!
            asked += uri
            val f = file(DocumentsContract.getDocumentId(uri))
            val name = extras.getString(Document.COLUMN_DISPLAY_NAME).orEmpty()
            val now = when (method) {
                "android:createDocument" -> File(f, name).also {
                    if (extras.getString(Document.COLUMN_MIME_TYPE) == Document.MIME_TYPE_DIR) it.mkdirs() else it.createNewFile()
                }
                "android:renameDocument" -> File(f.parentFile, name).also { f.renameTo(it) }
                else -> f.also { it.delete() }
            }
            return Bundle().apply { putParcelable("uri", DocumentsContract.buildDocumentUriUsingTree(uri, id(now))) }
        }

        override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
            asked += uri
            return ParcelFileDescriptor.open(file(DocumentsContract.getDocumentId(uri)), ParcelFileDescriptor.parseMode(mode))
        }

        override fun getType(uri: Uri) = null
        override fun insert(uri: Uri, values: ContentValues?) = null
        override fun delete(uri: Uri, selection: String?, args: Array<out String>?) = 0
        override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<out String>?) = 0
    }

    private companion object {
        const val AUTHORITY = "com.android.externalstorage.documents"
    }
}
