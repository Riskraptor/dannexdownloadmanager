package ke.co.kavangi.dannex.downloads

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.data.DownloadEntity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File
import java.io.FileNotFoundException

/**
 * Names that Android keeps taken in Download/Dannex: DDM installed again may not open, replace or
 * even see the files it saved before. Downloading one of them again must not stop with an error.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class HiddenFilesTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private val storage = Storage(ApplicationProvider.getApplicationContext<Context>())

    /** A folder that doesn't list what is in it. */
    private class Silent(path: String) : File(path) {
        override fun list(): Array<String> = emptyArray()
    }

    /** A name that can't be opened, deleted or replaced: a folder with a file in it stands for it. */
    private fun refused(dir: File, name: String) = File(File(dir, name).apply { mkdirs() }, "x").writeText("old")

    private fun item(dir: File, replace: Boolean = false) =
        DownloadEntity(url = "https://example.org/a", fileName = "film.mp4", dir = dir.path, replace = replace)

    @Test
    fun a_name_the_folder_does_not_list_is_taken_all_the_same() {
        val dir = tmp.newFolder()
        File(dir, "film.mp4").writeText("old")
        assertEquals("film (1).mp4", storage.uniqueName(Silent(dir.path), "film.mp4", emptySet()))
        File(dir, "film (1).mp4.ddm.part").writeText("old")
        assertEquals("film (2).mp4", storage.uniqueName(Silent(dir.path), "film.mp4", emptySet()))
    }

    @Test
    fun a_download_s_own_part_does_not_take_its_name() {
        val dir = tmp.newFolder()
        File(dir, "film.mp4.ddm.part").writeText("mine")
        assertEquals("film.mp4", storage.uniqueName(dir, "film.mp4", emptySet(), own = "film.mp4.ddm.part"))
        assertEquals("film.mp4", storage.uniqueName(Silent(dir.path), "film.mp4", emptySet(), own = "film.mp4.ddm.part"))
    }

    @Test
    fun a_new_part_whose_name_is_refused_is_numbered_on() {
        val dir = tmp.newFolder()
        refused(dir, "film.mp4.ddm.part")
        val (item, part) = storage.openPart(item(dir), fresh = true, inUse = setOf("film (1).mp4"))
        part.close()
        assertEquals("film (2).mp4", item.fileName)
        assertTrue(storage.partExists(item))
    }

    @Test
    fun a_part_to_go_on_with_is_never_swapped_for_another() {
        val dir = tmp.newFolder()
        refused(dir, "film.mp4.ddm.part")
        assertThrows(FileNotFoundException::class.java) { storage.openPart(item(dir), fresh = false) }
    }

    @Test
    fun a_finished_file_that_can_not_be_replaced_stays_and_the_new_one_is_numbered_on() {
        val dir = tmp.newFolder()
        refused(dir, "film.mp4")
        File(dir, "film.mp4.ddm.part").writeText("new")
        val saved = storage.place(File(dir, "film.mp4.ddm.part"), dir, item(dir, replace = true), emptySet())
        assertEquals(File(dir, "film (1).mp4"), saved)
        assertEquals("new", saved!!.readText())
        assertEquals("old", File(dir, "film.mp4/x").readText())
    }
}
