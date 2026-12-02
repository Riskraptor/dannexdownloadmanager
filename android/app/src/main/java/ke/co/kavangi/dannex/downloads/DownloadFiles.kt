package ke.co.kavangi.dannex.downloads

import android.net.Uri
import java.io.File

/** What a transfer needs of the phone's storage: its part file, a free name, the finished file. */
interface DownloadFiles {
    /** What a finished download became: its file (a path, when it has one) and its address. */
    data class Saved(val file: File?, val uri: Uri, val name: String)

    fun partFile(dir: File, name: String): File

    /** A name for [name] in [dir] no file and no other download ([inUse], lowercase) has. */
    fun uniqueName(dir: File, name: String, inUse: Set<String>, own: String? = null): String

    /** The complete [part] made the file [name] in [dir] (or copied into the folder [treeUri]). */
    suspend fun finish(part: File, dir: File, name: String, treeUri: String?, inUse: Set<String>): Saved
}
