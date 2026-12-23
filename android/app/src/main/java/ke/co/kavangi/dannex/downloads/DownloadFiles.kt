package ke.co.kavangi.dannex.downloads

import android.net.Uri
import ke.co.kavangi.dannex.data.DownloadEntity
import java.io.Closeable
import java.io.FileDescriptor
import java.io.File
import java.io.IOException
import java.nio.channels.FileChannel

/**
 * What a transfer needs of the phone's storage: the part its bytes go to while it runs (a file,
 * or a document in a folder picked with Android's picker, a memory card's included), a free
 * name, room for the file, and the finished file in its place.
 */
interface DownloadFiles {
    /** What a finished download became: its file (a path, when it has one) and its address. */
    data class Saved(val file: File?, val uri: Uri, val name: String)

    /** An open part: written at any place, closed when the transfer stops; [fd] for its disk's free space and to set room aside. */
    class Part(val channel: FileChannel, private val handle: Closeable? = null, val fd: FileDescriptor? = null) : Closeable {
        override fun close() {
            runCatching { channel.close() }
            runCatching { handle?.close() }
        }
    }

    /** There is less room than the file needs where it goes (or the folder's format can't hold its size). */
    class NoRoom(val tooBig: Boolean, message: String) : IOException(message)

    fun partFile(dir: File, name: String): File

    /** Whether [item]'s part is there (a resume goes on from it). */
    fun partExists(item: DownloadEntity): Boolean

    /** Whether the folder [item] goes to can be written in now (its card in, DDM's permission there). */
    fun reachable(item: DownloadEntity): Boolean

    /**
     * [item]'s part, made when [fresh] (an old one replaced), and [item] with its part's address
     * (a document's, when it is written straight into a picked folder). A new part whose name the
     * folder refuses gets another one, that no other download ([inUse], lowercase) has.
     */
    fun openPart(item: DownloadEntity, fresh: Boolean, inUse: Set<String> = emptySet()): Pair<DownloadEntity, Part>

    fun deletePart(item: DownloadEntity)

    /**
     * Whether [item]'s file is to be written front to back, over one connection: a memory card
     * fills everything before a far-off byte with zeros first.
     */
    fun inOrder(item: DownloadEntity): Boolean = false

    /**
     * Room for [item]'s file of [size] bytes ([done] of them already there), checked and set
     * aside on the disk where it can be: [NoRoom] when there isn't.
     */
    fun reserve(item: DownloadEntity, part: Part, size: Long, done: Long)

    /** A name for [name] in [dir] no file and no other download ([inUse], lowercase) has. */
    fun uniqueName(dir: File, name: String, inUse: Set<String>, own: String? = null): String

    /** The complete part made [item]'s file, in its folder, under its name (numbered on if taken meanwhile). */
    suspend fun finish(item: DownloadEntity, inUse: Set<String>): Saved
}
