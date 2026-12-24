package ke.co.kavangi.dannex.downloads

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.naming.Naming
import kotlinx.coroutines.suspendCancellableCoroutine
import java.io.File
import java.io.FileNotFoundException
import java.io.FileOutputStream
import java.io.RandomAccessFile
import kotlin.coroutines.resume

/**
 * Where downloads are saved, as real files the phone's Files and Gallery apps show:
 *
 * - by default in Download/Dannex, and with "Sort by kind" videos in Movies/Dannex, music in
 *   Music/Dannex, pictures in Pictures/Dannex and documents in Documents/Dannex (Android 11 and
 *   later let an app make files there without any storage permission; Android 10 and older ask
 *   once). Those four folders take only their own kinds of file, so the part (`<name>.ddm.part`,
 *   as on the desktop) is written in Download/Dannex and the finished file moved there;
 * - in a folder picked with Android's picker: by its path when it has one DDM may write in,
 *   otherwise straight into the picked folder's documents (a memory card's), the part renamed
 *   when complete. Never a copy left in DDM's own folder, which goes with the app.
 *
 * A folder that can no longer be written to falls back to Download/Dannex, and the app says so.
 */
class Storage(
    internal val context: Context,
    /** The phone's list of disks, for a memory card's format. */
    private val mounts: () -> String = { runCatching { File("/proc/self/mounts").readText() }.getOrDefault("") },
    private val minFreeBytes: () -> Long = { 0L },
) : DownloadFiles {

    /** A download's folders: where its part is written ([dir]), where its file goes when that is elsewhere ([dest]), or a picked folder's address. */
    data class Folder(val dir: File, val treeUri: String?, val dest: File? = null)

    /** Download/Dannex, or DDM's own folder when the phone's Download folder can't be written. */
    fun defaultDir(): File {
        val public = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), FOLDER)
        if (publicWritable() && writable(public)) return public
        return File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, FOLDER).apply { mkdirs() }
    }

    /** Android 11+, or the storage permission granted on older ones. */
    fun publicWritable(): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.R ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED

    /** The kind of file [name] is, for its folder: one of [Settings.FOLDER_KINDS]. */
    fun kindOf(name: String): String = Companion.kindOf(name)

    /** The phone's own folder for [kind] (Movies/Dannex…), or null for the kinds kept in Download/Dannex. */
    fun publicKindDir(kind: String): File? {
        val top = when (kind) {
            "video" -> Environment.DIRECTORY_MOVIES
            "music" -> Environment.DIRECTORY_MUSIC
            "pictures" -> Environment.DIRECTORY_PICTURES
            "documents" -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.KITKAT) Environment.DIRECTORY_DOCUMENTS else return null
            else -> return null
        }
        if (!publicWritable()) return null
        return File(Environment.getExternalStoragePublicDirectory(top), FOLDER)
    }

    /** Whether DDM may still write in the chosen folder [uri] (a card removed, access taken back: no). */
    fun reachable(uri: String): Boolean {
        if (uri.isEmpty()) return true
        val path = treePath(uri)
        if (path != null && writable(path)) return true
        val granted = context.contentResolver.persistedUriPermissions.any { it.uri.toString() == uri && it.isWritePermission }
        return granted && runCatching { androidx.documentfile.provider.DocumentFile.fromTreeUri(context, uri.toUri())?.canWrite() == true }.getOrDefault(false)
    }

    /** The chosen folders DDM can no longer write in (to say so, and offer to pick again). */
    fun lostFolders(s: Settings): List<String> =
        (
            listOf(s.folderLabel to s.folderUri, s.receivedLabel to s.receivedUri, s.torrentLabel to s.torrentUri) +
                s.kindFolders.values.map { it.second to it.first }
            )
            .filter { (_, uri) -> uri.isNotEmpty() && !reachable(uri) }
            .map { (label, _) -> label }

    /**
     * The folder for a download named [name] under [s]: a file a computer sent goes to the
     * received files' folder, others to their kind's (picked, or the phone's own with Sort by
     * kind), else the downloads' folder; [sub] a folder inside it (a computer's folder sent as a
     * folder).
     */
    fun folder(s: Settings, name: String? = null, received: Boolean = false, sub: String? = null): Folder {
        val kind = name?.let(::kindOf)
        val picked = when {
            received && s.receivedUri.isNotEmpty() -> s.receivedUri
            kind != null && s.kindFolders[kind] != null -> s.kindFolders.getValue(kind).first
            else -> s.folderUri
        }
        if (picked.isNotEmpty() && reachable(picked)) return folderAt(picked, sub)
        // Download/Dannex, or the phone's own folder for the kind.
        val base = defaultDir()
        val kindDir = if (s.sortByKind && picked.isEmpty() && kind != null) publicKindDir(kind) else null
        val publicBase = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), FOLDER)
        if (kindDir == null || base != publicBase) {
            return Folder(within(base, sub), null)
        }
        val dest = within(kindDir, sub)
        // Android 10 and older (the storage permission): any file anywhere, the part beside it.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return if (writable(dest)) Folder(dest, null) else Folder(within(base, sub), null)
        return Folder(within(base, sub), null, dest)
    }

    /**
     * The folder [folder] chooses for a file named [name], as the person knows it ("Movies/Dannex",
     * a picked folder's own name): to say where it will be before anything is saved. Nothing is
     * made in it. A [torrent] has its own.
     */
    fun folderName(s: Settings, name: String? = null, torrent: Boolean = false): String {
        val kind = name?.takeIf { !torrent }?.let(::kindOf)
        val picked = when {
            torrent && s.torrentUri.isNotEmpty() -> s.torrentUri to s.torrentLabel
            kind != null && s.kindFolders[kind] != null -> s.kindFolders.getValue(kind)
            else -> s.folderUri to s.folderLabel
        }
        val (uri, label) = picked
        if (uri.isNotEmpty() && reachable(uri)) return label.ifEmpty { treePath(uri)?.name ?: uri }
        val top = if (s.sortByKind && uri.isEmpty() && kind != null) publicKindDir(kind)?.parentFile?.name else null
        return "${top ?: Environment.DIRECTORY_DOWNLOADS}/$FOLDER"
    }

    /** The folder at [uri] (a document tree; empty: Download/Dannex), [sub] inside it. */
    fun folderAt(uri: String, sub: String? = null): Folder {
        if (uri.isEmpty() || !reachable(uri)) return Folder(within(defaultDir(), sub), null)
        val path = treePath(uri)
        if (path != null && writable(within(path, sub))) return Folder(within(path, sub), null)
        // A folder without a path DDM may write in (a memory card, a cloud app's, Movies picked
        // by hand): the part is a document in it. The path is where its name is kept unique.
        val tree = if (sub.isNullOrEmpty()) uri else subTree(uri, sub) ?: uri
        return Folder(within(workDir(), sub), tree)
    }

    /** Torrents need a path for every file: their own folder, else the downloads', else Download/Dannex. */
    fun torrentDir(s: Settings): File {
        val picked = s.torrentUri.ifEmpty { s.folderUri }
        val f = folderAt(picked)
        return if (f.treeUri == null) f.dir else defaultDir()
    }

    /** The path of a document tree on the phone's own storage (`primary:Download/X`), or null. */
    fun treePath(treeUri: String): File? = runCatching {
        val id = DocumentsContract.getTreeDocumentId(treeUri.toUri())
        val volume = id.substringBefore(':')
        if (!volume.equals("primary", ignoreCase = true)) return null
        File(Environment.getExternalStorageDirectory(), id.substringAfter(':', ""))
    }.getOrNull()

    /** Whether files can be made in [dir] (made if missing). */
    fun writable(dir: File): Boolean = runCatching {
        dir.mkdirs()
        val probe = File(dir, ".ddm-probe-${System.nanoTime()}")
        val ok = probe.createNewFile()
        probe.delete()
        ok
    }.getOrDefault(false)

    private fun workDir() = File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, FOLDER).apply { mkdirs() }

    // ---- the part --------------------------------------------------------------------------

    override fun partFile(dir: File, name: String) = File(dir, "$name$PART")

    override fun partExists(item: DownloadEntity): Boolean {
        val uri = item.partUri
        if (uri != null) return runCatching { DocumentsContract.isDocumentUri(context, uri.toUri()) && exists(uri.toUri()) }.getOrDefault(false)
        return partFile(File(item.dir), item.fileName).exists()
    }

    override fun reachable(item: DownloadEntity): Boolean {
        val tree = item.treeUri ?: return writable(File(item.dir))
        return runCatching { androidx.documentfile.provider.DocumentFile.fromTreeUri(context, tree.toUri())?.canWrite() == true }.getOrDefault(false)
    }

    private fun exists(doc: Uri): Boolean = runCatching {
        context.contentResolver.query(doc, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)?.use { it.moveToFirst() } == true
    }.getOrDefault(false)

    override fun openPart(item: DownloadEntity, fresh: Boolean, inUse: Set<String>): Pair<DownloadEntity, DownloadFiles.Part> {
        val tree = item.treeUri
        if (tree == null) {
            val (name, raf) = openFile(File(item.dir).apply { mkdirs() }, item.fileName, fresh, inUse)
            return item.copy(partUri = null, fileName = name) to DownloadFiles.Part(raf.channel, raf, raf.fd)
        }
        var doc = item.partUri?.toUri()
        if (fresh && doc != null) {
            runCatching { DocumentsContract.deleteDocument(context.contentResolver, doc) }
            doc = null
        }
        if (doc == null || !exists(doc)) {
            val parent = DocumentsContract.buildDocumentUriUsingTree(tree.toUri(), folderId(tree.toUri()))
            doc = DocumentsContract.createDocument(context.contentResolver, parent, "application/octet-stream", item.fileName + PART)
                ?: throw java.io.IOException("the folder took no new file")
        }
        val pfd = context.contentResolver.openFileDescriptor(doc, "rw") ?: throw java.io.IOException("the folder's file didn't open")
        val out = FileOutputStream(pfd.fileDescriptor)
        return item.copy(partUri = doc.toString()) to DownloadFiles.Part(out.channel, java.io.Closeable { out.close(); pfd.close() }, pfd.fileDescriptor)
    }

    /**
     * [name]'s part opened in [dir], and the name it got. Android refuses some names in a folder
     * that takes every other: one whose file another app made, or DDM itself before it was
     * installed again, and one whose file was deleted while its list of files still has it. A new
     * download is numbered on then, rather than stopped.
     */
    private fun openFile(dir: File, name: String, fresh: Boolean, inUse: Set<String>): Pair<String, RandomAccessFile> {
        val refused = mutableSetOf<String>()
        var own = name
        while (true) {
            val part = partFile(dir, own)
            if (fresh) part.delete()
            try {
                return own to RandomAccessFile(part, "rw")
            } catch (e: FileNotFoundException) {
                if (!fresh || refused.size >= MAX_REFUSED || !writable(dir)) throw e
            }
            refused += own.lowercase()
            own = uniqueName(dir, name, inUse + refused)
        }
    }

    override fun deletePart(item: DownloadEntity) {
        item.partUri?.let { runCatching { DocumentsContract.deleteDocument(context.contentResolver, it.toUri()) } }
        partFile(File(item.dir), item.fileName).delete()
    }

    override fun inOrder(item: DownloadEntity): Boolean = card(item.treeUri) != null

    /** The memory card the picked folder [tree] is on, if it is on one. */
    private fun card(tree: String?): String? = tree?.let { Cards.volume(it.toUri()) }

    override fun reserve(item: DownloadEntity, part: DownloadFiles.Part, size: Long, done: Long) {
        if (size <= 0) return
        val card = card(item.treeUri)
        val format = card?.let { Cards.format(mounts(), it) }
        if (Cards.tooBig(size, format)) throw DownloadFiles.NoRoom(true, "too big for the card's format")
        val fd = part.fd ?: return
        val free = runCatching { Os.fstatvfs(fd).let { it.f_bavail * it.f_frsize } }.getOrNull()
        // What the part holds on the disk already (all of it once set aside) isn't asked for again.
        val need = Rules.stillNeeds(size, done, runCatching { Os.fstat(fd).st_blocks * 512 }.getOrNull())
        if (free != null && need + minFreeBytes() > free) throw DownloadFiles.NoRoom(false, "needs $need, $free free")
        // A card's file grows as it is written ([inOrder]): its size set now would write it full of
        // zeros first. Only where its format isn't told is a size that FAT32 refuses still tried, so
        // that it is said now and not after 4 GB.
        if (card != null && (size < Cards.FAT_LIMIT || format != null)) return
        try {
            Os.posix_fallocate(fd, 0, size)
        } catch (e: ErrnoException) {
            when (e.errno) {
                OsConstants.ENOSPC -> throw DownloadFiles.NoRoom(false, "no space")
                OsConstants.EFBIG -> throw DownloadFiles.NoRoom(true, "too big for the folder's format")
                // Not offered by this disk (a memory card's, some phones' storage): the size alone.
                else -> Unit
            }
        }
        try {
            Os.ftruncate(fd, size)
        } catch (e: ErrnoException) {
            if (e.errno == OsConstants.EFBIG) throw DownloadFiles.NoRoom(true, "too big for the folder's format")
        }
    }

    /**
     * A name for [name] in [dir] that no file there has (letter case aside) and no other
     * download into it uses ([inUse], lowercase), numbered as the desktop numbers duplicates.
     */
    override fun uniqueName(dir: File, name: String, inUse: Set<String>, own: String?): String {
        // This download's own part file doesn't take its name.
        val there = (dir.list() ?: emptyArray()).map { it.lowercase() }.toSet() - setOfNotNull(own?.lowercase())
        // Android doesn't list files that another app made here, or DDM itself before it was
        // installed again, though their names are taken: each name is asked for as well.
        fun hidden(n: String) = !n.equals(own, ignoreCase = true) && File(dir, n).exists()
        return Naming.unique(Naming.clamp(name, Naming.MAX_NAME - PART.length)) { n ->
            n in there || n in inUse || "$n$PART".lowercase() in there || hidden(n) || hidden("$n$PART")
        }
    }

    /** Whether a file named [name] is already where a download into [folder] ends up. */
    fun taken(folder: Folder, name: String): Boolean {
        val tree = folder.treeUri
        if (tree != null) return childOf(tree, name) != null
        return File(folder.dest ?: folder.dir, name).exists()
    }

    // ---- the finished file -------------------------------------------------------------------

    override suspend fun finish(item: DownloadEntity, inUse: Set<String>): DownloadFiles.Saved {
        val part = item.partUri
        val tree = item.treeUri
        if (part != null && tree != null) finishDocument(item, part.toUri(), tree)?.let { return it }
        val work = File(item.dir)
        val src = partFile(work, item.fileName)
        if (tree != null && part == null) {
            // A download from before parts were written into picked folders: copied there.
            copyToTree(src, tree, item.fileName)?.let { doc ->
                src.delete()
                return DownloadFiles.Saved(null, doc, item.fileName)
            }
        }
        val wanted = item.destDir?.let(::File) ?: work
        val dest = place(src, wanted, item, inUse) ?: place(src, defaultDir(), item, inUse)
            ?: throw java.io.IOException("the finished file couldn't be put in its folder")
        scan(dest)
        return DownloadFiles.Saved(dest, contentUri(dest), dest.name)
    }

    /** [src] moved into [dir] under [item]'s name (replacing, or numbered on), or null when [dir] takes no file. */
    internal fun place(src: File, dir: File, item: DownloadEntity, inUse: Set<String>): File? {
        if (!dir.exists() && !dir.mkdirs()) return null
        val name = if (item.replace) Naming.clamp(item.fileName, Naming.MAX_NAME - PART.length) else uniqueName(dir, item.fileName, inUse, own = src.name)
        var dest = File(dir, name)
        // One that Android doesn't let DDM delete (another app's) stays; the new file is numbered on.
        if (item.replace && dest.exists() && dest != src && !dest.delete()) dest = File(dir, uniqueName(dir, item.fileName, inUse, own = src.name))
        if (src.renameTo(dest)) return dest
        return runCatching {
            src.copyTo(dest, overwrite = item.replace)
            src.delete()
            dest
        }.getOrNull()
    }

    /** The part document renamed to the finished name (numbered on, or replacing the one there). */
    private fun finishDocument(item: DownloadEntity, part: Uri, tree: String): DownloadFiles.Saved? = runCatching {
        val r = context.contentResolver
        var name = item.fileName
        val existing = childOf(tree, name)
        if (existing != null) {
            if (item.replace) {
                DocumentsContract.deleteDocument(r, existing)
            } else {
                val names = childNames(tree)
                name = Naming.unique(name) { it in names }
            }
        }
        val renamed = DocumentsContract.renameDocument(r, part, name) ?: part
        DownloadFiles.Saved(null, renamed, name)
    }.getOrNull()

    internal fun childNames(tree: String): Set<String> = runCatching {
        val t = tree.toUri()
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(t, folderId(t))
        context.contentResolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { c ->
            buildSet { while (c.moveToNext()) add(c.getString(0).lowercase()) }
        } ?: emptySet()
    }.getOrDefault(emptySet())

    private fun childOf(tree: String, name: String): Uri? = runCatching {
        val t = tree.toUri()
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(t, folderId(t))
        val cols = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME)
        context.contentResolver.query(children, cols, null, null, null)?.use { c ->
            while (c.moveToNext()) {
                if (c.getString(1).equals(name, ignoreCase = true)) return DocumentsContract.buildDocumentUriUsingTree(t, c.getString(0))
            }
            null
        }
    }.getOrNull()

    /** The folder a picked address stands for: the picked one (`tree/X`), or one inside it (`tree/X/document/Y`, [subTree]). */
    internal fun folderId(tree: Uri): String =
        if (tree.pathSegments.size > 2) DocumentsContract.getDocumentId(tree) else DocumentsContract.getTreeDocumentId(tree)

    /**
     * The picked folder [tree]'s folder [sub] (made where missing), addressed as a document of
     * [tree]: the person's permission is for addresses that begin with the picked folder's, and
     * a tree address of its own would be refused.
     */
    private fun subTree(tree: String, sub: String): String? = runCatching {
        val t = tree.toUri()
        var docId = folderId(t)
        for (part in sub.split('/').filter { it.isNotBlank() }) {
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(t, docId)
            val found = context.contentResolver.query(
                children,
                arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE),
                null, null, null,
            )?.use { c ->
                var id: String? = null
                while (c.moveToNext()) if (c.getString(1) == part && c.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR) id = c.getString(0)
                id
            }
            docId = found ?: DocumentsContract.getDocumentId(
                DocumentsContract.createDocument(
                    context.contentResolver,
                    DocumentsContract.buildDocumentUriUsingTree(t, docId),
                    DocumentsContract.Document.MIME_TYPE_DIR,
                    part,
                ) ?: return null,
            )
        }
        DocumentsContract.buildDocumentUriUsingTree(t, docId).toString()
    }.getOrNull()

    private fun copyToTree(file: File, treeUri: String, name: String): Uri? = runCatching {
        val tree = treeUri.toUri()
        val parent = DocumentsContract.buildDocumentUriUsingTree(tree, folderId(tree))
        val doc = DocumentsContract.createDocument(context.contentResolver, parent, MediaKinds.mimeOf(name), name)
            ?: return null
        val ok = context.contentResolver.openOutputStream(doc)?.use { out -> file.inputStream().use { it.copyTo(out, 1 shl 16) } } != null
        if (!ok) {
            DocumentsContract.deleteDocument(context.contentResolver, doc)
            return null
        }
        doc
    }.getOrNull()

    // ---- a finished file moved -------------------------------------------------------------------

    /** Why a finished file stayed where it was. */
    enum class NotMoved { UNREACHABLE, NO_ROOM, TOO_BIG, FAILED }

    /**
     * Finished download [item]'s file moved into the folder [tree] picked with Android's picker,
     * under its name (numbered on when the folder has a file of that name). A file is copied
     * whole before the old one goes, so a failure leaves it where it was, as it was.
     */
    suspend fun move(item: DownloadEntity, tree: String): Result<DownloadFiles.Saved> {
        fun no(why: NotMoved) = Result.failure<DownloadFiles.Saved>(Moving(why))
        if (!reachable(tree)) return no(NotMoved.UNREACHABLE)
        val from = File(item.dir, item.fileName).takeIf { item.treeUri == null && it.isFile }
        val fromDoc = if (from == null) item.contentUri?.toUri() ?: return no(NotMoved.FAILED) else null
        val to = folderAt(tree)
        val read = { from?.inputStream() ?: context.contentResolver.openInputStream(fromDoc!!) }
        val target = to.treeUri
        if (target == null) {
            val dir = to.dir.apply { mkdirs() }
            if (from != null && from.parentFile?.canonicalFile == dir.canonicalFile) return Result.success(DownloadFiles.Saved(from, contentUri(from), from.name))
            val dest = File(dir, uniqueName(dir, item.fileName, emptySet()))
            if (from == null || !from.renameTo(dest)) {
                val size = from?.length() ?: item.size
                if (size > 0 && free(dir) in 0 until size + minFreeBytes()) return no(NotMoved.NO_ROOM)
                if (!copy(read) { dest.outputStream() }) {
                    dest.delete()
                    return no(NotMoved.FAILED)
                }
                dropSource(from, fromDoc)
            }
            from?.let { scan(it) }
            scan(dest)
            return Result.success(DownloadFiles.Saved(dest, contentUri(dest), dest.name))
        }
        // Said before the copy, not when the card is full or 4 GB into a film.
        val size = from?.length() ?: item.size
        if (Cards.tooBig(size, card(target)?.let { Cards.format(mounts(), it) })) return no(NotMoved.TOO_BIG)
        if (size > 0 && (cardDir(target)?.let(::free) ?: -1) in 0 until size + minFreeBytes()) return no(NotMoved.NO_ROOM)
        val names = childNames(target)
        val name = Naming.unique(item.fileName) { it in names }
        val r = context.contentResolver
        val doc = runCatching {
            val t = target.toUri()
            DocumentsContract.createDocument(r, DocumentsContract.buildDocumentUriUsingTree(t, folderId(t)), MediaKinds.mimeOf(name), name)
        }.getOrNull() ?: return no(NotMoved.FAILED)
        if (!copy(read) { r.openOutputStream(doc) }) {
            runCatching { DocumentsContract.deleteDocument(r, doc) }
            return no(NotMoved.FAILED)
        }
        dropSource(from, fromDoc)
        from?.let { scan(it) }
        return Result.success(DownloadFiles.Saved(null, doc, name))
    }

    /** A move that didn't happen, and why. */
    class Moving(val why: NotMoved) : java.io.IOException(why.name)

    /** [input]'s bytes written to [output]; false when either can't be opened or a write fails. */
    internal fun copy(input: () -> java.io.InputStream?, output: () -> java.io.OutputStream?): Boolean = runCatching {
        val src = input() ?: return false
        src.use { i ->
            val dst = output() ?: return false
            dst.use { o -> i.copyTo(o, 1 shl 16) }
        }
        true
    }.getOrDefault(false)

    /** The moved file's old copy off the phone: its path, else its document or media entry. */
    private fun dropSource(from: File?, doc: Uri?) {
        if (from != null) {
            from.delete()
            return
        }
        val uri = doc ?: return
        runCatching<Unit> {
            if (DocumentsContract.isDocumentUri(context, uri)) DocumentsContract.deleteDocument(context.contentResolver, uri)
            else context.contentResolver.delete(uri, null, null)
        }
    }

    /** Tell the media index (Files, Gallery, music players) about [file]. */
    suspend fun scan(file: File): Uri? = suspendCancellableCoroutine { cont ->
        MediaScannerConnection.scanFile(context, arrayOf(file.absolutePath), null) { _, uri ->
            if (cont.isActive) cont.resume(uri)
        }
    }

    /** An address other apps can open [file] by (the installer, a viewer, the share sheet). */
    fun contentUri(file: File): Uri =
        FileProvider.getUriForFile(context, "${context.packageName}.files", file)

    /** Free space where [dir] is (or will be made), in bytes; -1: not known. */
    fun free(dir: File): Long = runCatching {
        generateSequence(dir) { it.parentFile }.firstOrNull { it.exists() }?.usableSpace ?: -1L
    }.getOrDefault(-1)

    /** Free space where [item]'s bytes go: its folder's disk, a memory card's included (-1: not known). */
    fun freeFor(item: DownloadEntity): Long {
        val tree = item.treeUri ?: return free(File(item.destDir ?: item.dir))
        return cardDir(tree)?.let(::free) ?: -1
    }

    /** The bytes [item]'s part holds on its disk already, set aside or written (null: not known). */
    fun onDisk(item: DownloadEntity): Long? = runCatching {
        val doc = item.partUri
        if (doc == null) {
            Os.stat(partFile(File(item.dir), item.fileName).path).st_blocks * 512
        } else {
            context.contentResolver.openFileDescriptor(doc.toUri(), "r")?.use { Os.fstat(it.fileDescriptor).st_blocks * 512 }
        }
    }.getOrNull()

    /** DDM's own folder on the memory card the picked folder [tree] is on: its disk can be asked about without a permission. */
    private fun cardDir(tree: String): File? = runCatching {
        val volume = DocumentsContract.getTreeDocumentId(tree.toUri()).substringBefore(':')
        if (volume.equals("primary", ignoreCase = true)) return Environment.getExternalStorageDirectory()
        context.getExternalFilesDirs(null).firstOrNull { it != null && it.path.contains("/$volume/", ignoreCase = true) }
    }.getOrNull()

    companion object {
        /** The phone's folder for DDM's files, in Download (and Movies, Music, Pictures, Documents). */
        const val FOLDER = "Dannex"

        /** The part file's suffix, as the desktop's (`.ddm.part`). */
        const val PART = ".ddm.part"

        /** Names tried for a new part before the folder itself is taken to refuse it. */
        private const val MAX_REFUSED = 20

        fun kindOf(name: String): String = when (MediaKinds.kind(name)) {
            MediaKinds.Kind.VIDEO -> "video"
            MediaKinds.Kind.AUDIO -> "music"
            MediaKinds.Kind.IMAGE -> "pictures"
            MediaKinds.Kind.DOCUMENT -> "documents"
            MediaKinds.Kind.APP -> "apps"
            else -> "other"
        }

        /** [base]/[sub], each part of [sub] a clean name, `..` and empty parts dropped. */
        fun within(base: File, sub: String?): File {
            val parts = cleanSub(sub) ?: return base
            return File(base, parts)
        }

        /** A computer's folder name (`Photos/2024`), each part cleaned as a name is; null when nothing is left. */
        fun cleanSub(sub: String?): String? = sub?.replace('\\', '/')?.split('/')
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() && it != "." && it != ".." }
            ?.map(Naming::sanitize)
            ?.takeIf { it.isNotEmpty() }
            ?.joinToString("/")
    }
}

