package ke.co.kavangi.dannex.downloads

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.naming.Naming
import kotlinx.coroutines.suspendCancellableCoroutine
import java.io.File
import kotlin.coroutines.resume

/**
 * Where downloads are saved. By default the phone's Download folder, in `DDM`, as real files
 * (Android 11 and later let an app make files there without any storage permission; Android 10
 * and older ask once). The part file is `<name>.ddm.part` beside it, as on the desktop, renamed
 * when complete. A folder chosen in Settings is written to directly when it is one of the
 * phone's own folders an app may write to, otherwise each finished file is copied into it.
 */
class Storage(private val context: Context) : DownloadFiles {

    /** A download's folder: a path, and the chosen folder's address when the file goes there. */
    data class Folder(val dir: File, val treeUri: String?)

    /** Download/DDM, or DDM's own folder when the phone's Download folder can't be written. */
    fun defaultDir(): File {
        val public = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), FOLDER)
        if (publicWritable() && writable(public)) return public
        return File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, FOLDER).apply { mkdirs() }
    }

    /** Android 11+, or the storage permission granted on older ones. */
    fun publicWritable(): Boolean =
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.R ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED

    /** The kind of file [name] is, for its folder: `video`, `music`, `apps`, or null (the rest). */
    fun kindOf(name: String): String? = when (ke.co.kavangi.dannex.naming.MediaKinds.kind(name)) {
        ke.co.kavangi.dannex.naming.MediaKinds.Kind.VIDEO -> "video"
        ke.co.kavangi.dannex.naming.MediaKinds.Kind.AUDIO -> "music"
        ke.co.kavangi.dannex.naming.MediaKinds.Kind.APP -> "apps"
        else -> null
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
        (listOf(s.folderLabel to s.folderUri, s.receivedLabel to s.receivedUri) + s.kindFolders.values.map { it.second to it.first })
            .filter { (_, uri) -> uri.isNotEmpty() && !reachable(uri) }
            .map { (label, _) -> label }

    /**
     * The folder for a download named [name] under [s]: a file a computer sent goes to the
     * received files' folder, others to their kind's, else the downloads' folder; one that can
     * no longer be written to falls back to Download/Dannex (and the app says so).
     */
    fun folder(s: Settings, name: String? = null, received: Boolean = false): Folder {
        val chosen = when {
            received && s.receivedUri.isNotEmpty() -> s.receivedUri
            name != null && kindOf(name)?.let { s.kindFolders[it] } != null -> s.kindFolders[kindOf(name)]!!.first
            else -> s.folderUri
        }
        return folderAt(chosen)
    }

    /** The folder at [uri] (a document tree; empty: Download/Dannex). */
    fun folderAt(uri: String): Folder {
        if (uri.isEmpty() || !reachable(uri)) return Folder(defaultDir(), null)
        val path = treePath(uri)
        if (path != null && writable(path)) return Folder(path, null)
        // A folder without a path (a memory card, a cloud app's): the work is done in DDM's own
        // folder and the finished file copied there.
        val work = File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: context.filesDir, FOLDER)
        return Folder(work.apply { mkdirs() }, uri)
    }

    /** Torrents need a path for every file: the chosen folder when it has one, else Download/DDM. */
    fun torrentDir(s: Settings): File = folder(s).let { if (it.treeUri == null) it.dir else defaultDir() }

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

    override fun partFile(dir: File, name: String) = File(dir, "$name$PART")

    /**
     * A name for [name] in [dir] that no file there has (letter case aside) and no other
     * download into it uses ([inUse], lowercase), numbered as the desktop numbers duplicates.
     */
    override fun uniqueName(dir: File, name: String, inUse: Set<String>, own: String?): String {
        // This download's own part file doesn't take its name.
        val there = (dir.list() ?: emptyArray()).map { it.lowercase() }.toSet() - setOfNotNull(own?.lowercase())
        return Naming.unique(Naming.clamp(name, Naming.MAX_NAME - PART.length)) { n ->
            n in there || n in inUse || "$n$PART".lowercase() in there
        }
    }

    /**
     * The complete [part] made the file [name] in [dir] (numbered on if that name was taken
     * meanwhile), or copied into the chosen folder [treeUri]; told to the media index.
     */
    override suspend fun finish(part: File, dir: File, name: String, treeUri: String?, inUse: Set<String>): DownloadFiles.Saved {
        val finalName = uniqueName(dir, name, inUse, own = part.name)
        val dest = File(dir, finalName)
        if (!part.renameTo(dest)) {
            part.copyTo(dest, overwrite = false)
            part.delete()
        }
        if (treeUri != null) {
            copyToTree(dest, treeUri, finalName)?.let { doc ->
                dest.delete()
                return DownloadFiles.Saved(null, doc, finalName)
            }
        }
        scan(dest)
        return DownloadFiles.Saved(dest, contentUri(dest), finalName)
    }

    private fun copyToTree(file: File, treeUri: String, name: String): Uri? = runCatching {
        val tree = treeUri.toUri()
        val parent = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        val doc = DocumentsContract.createDocument(context.contentResolver, parent, MediaKinds.mimeOf(name), name)
            ?: return null
        context.contentResolver.openOutputStream(doc)?.use { out -> file.inputStream().use { it.copyTo(out, 1 shl 16) } }
        doc
    }.getOrNull()

    /** Tell the media index (Files, Gallery, music players) about [file]. */
    suspend fun scan(file: File): Uri? = suspendCancellableCoroutine { cont ->
        MediaScannerConnection.scanFile(context, arrayOf(file.absolutePath), null) { _, uri ->
            if (cont.isActive) cont.resume(uri)
        }
    }

    /** An address other apps can open [file] by (the installer, a viewer, the share sheet). */
    fun contentUri(file: File): Uri =
        FileProvider.getUriForFile(context, "${context.packageName}.files", file)

    /** Free space where [dir] is, in bytes. */
    fun free(dir: File): Long = runCatching { (dir.takeIf { it.exists() } ?: dir.parentFile ?: dir).usableSpace }.getOrDefault(-1)

    companion object {
        /** What a finished download became: its file (a path, when it has one) and its address. */
        /** The phone's folder for DDM's files, in Download. */
        const val FOLDER = "Dannex"

        /** The part file's suffix, as the desktop's (`.ddm.part`). */
        const val PART = ".ddm.part"
    }
}
