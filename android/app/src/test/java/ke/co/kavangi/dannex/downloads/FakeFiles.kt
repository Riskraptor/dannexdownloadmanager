package ke.co.kavangi.dannex.downloads

import android.net.Uri
import ke.co.kavangi.dannex.data.DownloadEntity
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.MappedByteBuffer
import java.nio.channels.FileChannel
import java.nio.channels.FileLock
import java.nio.channels.ReadableByteChannel
import java.nio.channels.WritableByteChannel

/** Downloads kept in a plain folder, finished by renaming the part file; its troubles on demand. */
class FakeFiles : DownloadFiles {
    /** Room left on the disk (bytes); null: plenty. */
    var room: Long? = null

    /** The folder can't hold a file this large (a memory card's 4 GB). */
    var tooBig = false

    /** The folder is out of reach: its card taken out, its permission taken back. */
    var gone = false

    /** The folder is on a memory card: written front to back. */
    var card = false

    /** What every write throws. */
    var writeFails: IOException? = null

    /** What opening the part throws. */
    var openFails: RuntimeException? = null

    override fun partFile(dir: File, name: String) = File(dir, "$name.ddm.part")

    override fun reachable(item: DownloadEntity) = !gone

    override fun partExists(item: DownloadEntity) = !gone && partFile(File(item.dir), item.fileName).exists()

    override fun openPart(item: DownloadEntity, fresh: Boolean, inUse: Set<String>): Pair<DownloadEntity, DownloadFiles.Part> {
        openFails?.let { throw it }
        val f = partFile(File(item.dir), item.fileName)
        if (fresh) f.delete()
        val raf = RandomAccessFile(f, "rw")
        val channel = writeFails?.let { Failing(raf.channel, it) } ?: raf.channel
        return item to DownloadFiles.Part(channel, raf)
    }

    override fun inOrder(item: DownloadEntity) = card

    override fun deletePart(item: DownloadEntity) {
        partFile(File(item.dir), item.fileName).delete()
    }

    override fun reserve(item: DownloadEntity, part: DownloadFiles.Part, size: Long, done: Long) {
        if (tooBig) throw DownloadFiles.NoRoom(true, "EFBIG (File too large)")
        room?.let { if (size - done > it) throw DownloadFiles.NoRoom(false, "ENOSPC (No space left on device)") }
    }

    override fun uniqueName(dir: File, name: String, inUse: Set<String>, own: String?) = name

    override suspend fun finish(item: DownloadEntity, inUse: Set<String>): DownloadFiles.Saved {
        val f = File(item.dir, item.fileName)
        partFile(File(item.dir), item.fileName).renameTo(f)
        return DownloadFiles.Saved(f, Uri.fromFile(f), item.fileName)
    }

    /** A file that opens and takes no byte. */
    private class Failing(private val real: FileChannel, private val why: IOException) : FileChannel() {
        override fun write(src: ByteBuffer?): Int = throw why
        override fun write(srcs: Array<out ByteBuffer>?, offset: Int, length: Int): Long = throw why
        override fun write(src: ByteBuffer?, position: Long): Int = throw why
        override fun read(dst: ByteBuffer?): Int = real.read(dst)
        override fun read(dsts: Array<out ByteBuffer>?, offset: Int, length: Int): Long = real.read(dsts, offset, length)
        override fun read(dst: ByteBuffer?, position: Long): Int = real.read(dst, position)
        override fun position(): Long = real.position()
        override fun position(newPosition: Long): FileChannel = apply { real.position(newPosition) }
        override fun size(): Long = real.size()
        override fun truncate(size: Long): FileChannel = apply { real.truncate(size) }
        override fun force(metaData: Boolean) = real.force(metaData)
        override fun transferTo(position: Long, count: Long, target: WritableByteChannel?): Long = real.transferTo(position, count, target)
        override fun transferFrom(src: ReadableByteChannel?, position: Long, count: Long): Long = throw why
        override fun map(mode: MapMode?, position: Long, size: Long): MappedByteBuffer = real.map(mode, position, size)
        override fun lock(position: Long, size: Long, shared: Boolean): FileLock = real.lock(position, size, shared)
        override fun tryLock(position: Long, size: Long, shared: Boolean): FileLock = real.tryLock(position, size, shared)
        override fun implCloseChannel() = real.close()
    }
}
