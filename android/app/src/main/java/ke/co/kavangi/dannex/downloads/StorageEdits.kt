package ke.co.kavangi.dannex.downloads

import android.provider.DocumentsContract
import androidx.core.net.toUri
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.naming.Naming
import java.io.File

/** Why a file kept its name. */
enum class NotRenamed { TAKEN, FAILED }

/** A change of a file that didn't happen, and why. */
class Unchanged(val why: NotRenamed) : java.io.IOException(why.name)

/**
 * [asked] as the new name of a file called [old]: cleaned as every name is, and with [old]'s
 * extension when the person typed none (a file without it opens in nothing).
 */
fun renamed(old: String, asked: String): String {
    val name = Naming.sanitize(asked.trim())
    val ext = old.substringAfterLast('.', "")
    return if (ext.isEmpty() || ext.length > 8 || name.substringAfterLast('.', "").equals(ext, ignoreCase = true) || MediaKinds.kind(name) != MediaKinds.Kind.OTHER) name else "$name.$ext"
}

/**
 * [item]'s file on the phone under [name] (as [renamed] makes it): the finished one, or the part
 * of one still downloading (which must not run). Answers the row as it is then.
 */
suspend fun Storage.rename(item: DownloadEntity, name: String, inUse: Set<String>): Result<DownloadEntity> {
    fun no(why: NotRenamed) = Result.failure<DownloadEntity>(Unchanged(why))
    if (name.isBlank()) return no(NotRenamed.FAILED)
    if (name == item.fileName) return Result.success(item)
    val done = item.state == DownloadState.DONE
    val doc = (if (done) item.contentUri?.takeIf { item.treeUri != null } else item.partUri)?.toUri()
    if (doc != null) {
        val tree = item.treeUri ?: return no(NotRenamed.FAILED)
        if (!name.equals(item.fileName, ignoreCase = true) && name.lowercase() in childNames(tree)) return no(NotRenamed.TAKEN)
        val to = runCatching { DocumentsContract.renameDocument(context.contentResolver, doc, if (done) name else name + Storage.PART) }
            .getOrElse { return no(NotRenamed.FAILED) } ?: doc
        return Result.success(if (done) item.copy(fileName = name, contentUri = to.toString()) else item.copy(fileName = name, partUri = to.toString(), ownName = true))
    }
    val dir = File(item.dir)
    val same = name.equals(item.fileName, ignoreCase = true)
    if (!same && (File(dir, name).exists() || name.lowercase() in inUse)) return no(NotRenamed.TAKEN)
    if (!done) {
        if (!same && item.destDir != null && File(item.destDir, name).exists()) return no(NotRenamed.TAKEN)
        val part = partFile(dir, item.fileName)
        if (part.exists() && !part.renameTo(partFile(dir, name))) return no(NotRenamed.FAILED)
        return Result.success(item.copy(fileName = name, ownName = true))
    }
    val from = File(dir, item.fileName)
    val to = File(dir, name)
    if (!from.isFile || !from.renameTo(to)) return no(NotRenamed.FAILED)
    scan(from)
    scan(to)
    return Result.success(item.copy(fileName = name, contentUri = contentUri(to).toString()))
}

/**
 * Unfinished [item] (which must not run) sent to another folder, [tree]: what is on the phone of
 * it goes there first, so that it goes on from where it was.
 */
fun Storage.redirect(item: DownloadEntity, tree: String, inUse: Set<String>): Result<DownloadEntity> {
    fun no(why: Storage.NotMoved) = Result.failure<DownloadEntity>(Storage.Moving(why))
    if (!reachable(tree)) return no(Storage.NotMoved.UNREACHABLE)
    val to = folderAt(tree)
    val old = partFile(File(item.dir), item.fileName)
    val oldDoc = item.partUri?.toUri()
    val has = partExists(item)
    if (to.treeUri == null) {
        if (item.treeUri == null && File(item.dir) == to.dir) return Result.success(item.copy(destDir = null))
        val name = uniqueName(to.dir, item.fileName, inUse)
        val part = partFile(to.dir, name)
        if (has && (oldDoc != null || !old.renameTo(part))) {
            if (free(to.dir) in 0 until item.size.coerceAtLeast(item.done)) return no(Storage.NotMoved.NO_ROOM)
            if (!copy({ if (oldDoc != null) context.contentResolver.openInputStream(oldDoc) else old.inputStream() }) { part.outputStream() }) {
                part.delete()
                return no(Storage.NotMoved.FAILED)
            }
            deletePart(item)
        }
        return Result.success(item.copy(fileName = name, dir = to.dir.path, treeUri = null, destDir = null, partUri = null))
    }
    val target = to.treeUri
    val name = Naming.unique(item.fileName) { it in childNames(target) }
    val moved = item.copy(fileName = name, dir = to.dir.path, treeUri = target, destDir = null, partUri = null)
    if (!has) return Result.success(moved)
    val t = target.toUri()
    val doc = runCatching {
        DocumentsContract.createDocument(context.contentResolver, DocumentsContract.buildDocumentUriUsingTree(t, folderId(t)), "application/octet-stream", name + Storage.PART)
    }.getOrNull() ?: return no(Storage.NotMoved.FAILED)
    if (!copy({ if (oldDoc != null) context.contentResolver.openInputStream(oldDoc) else old.inputStream() }) { context.contentResolver.openOutputStream(doc) }) {
        runCatching { DocumentsContract.deleteDocument(context.contentResolver, doc) }
        return no(Storage.NotMoved.FAILED)
    }
    deletePart(item)
    return Result.success(moved.copy(partUri = doc.toString()))
}

/** [item]'s finished file's bytes, or null when it is no longer there. */
fun Storage.open(item: DownloadEntity): java.io.InputStream? = runCatching {
    val f = File(item.dir, item.fileName)
    if (item.treeUri == null && f.isFile) f.inputStream() else item.contentUri?.toUri()?.let(context.contentResolver::openInputStream)
}.getOrNull()
