package ke.co.kavangi.dannex.downloads

import android.net.Uri
import android.provider.DocumentsContract
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Checksums
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.queues.Queues
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File

/*
 * What the person does to one download or its file by hand: its name, its folder, its queue and
 * place there, its address renewed, downloaded again, its checksum. A running one is stopped for
 * as long as its file is changed, and goes on from where it was.
 */

/** The name of the folder [d]'s file is in, for "Saved in …". */
fun Downloads.savedIn(d: DownloadEntity): String? = when {
    d.treeUri != null -> settings.value.let { s ->
        (listOf(s.folderUri to s.folderLabel, s.receivedUri to s.receivedLabel) + s.kindFolders.values.map { it.first to it.second })
            .firstOrNull { d.treeUri.startsWith(it.first) && it.first.isNotEmpty() }?.second
    }
    else -> File(d.destDir ?: d.dir).let { dir ->
        val top = dir.parentFile?.name
        if (dir.name == Storage.FOLDER && top != null) "$top/${dir.name}" else dir.name
    }
}

fun Downloads.problemText(p: Problem?): String = context.getString(
    when (p) {
        Problem.NETWORK -> R.string.problem_network
        Problem.SERVER -> R.string.problem_server
        Problem.GONE -> R.string.problem_gone
        Problem.DENIED -> R.string.problem_denied
        Problem.DISK_FULL -> R.string.problem_disk_full
        Problem.STORAGE -> R.string.problem_storage
        Problem.CHANGED -> R.string.problem_changed
        Problem.WEB_PAGE -> if (own()?.looks == true) R.string.problem_page_look else R.string.problem_web_page
        Problem.TOO_BIG -> R.string.problem_too_big
        Problem.PROTECTED -> R.string.problem_protected
        Problem.NO_JOIN -> R.string.problem_no_join
        Problem.SIGN_IN -> R.string.problem_sign_in
        Problem.SITE_BUSY -> R.string.problem_site_busy
        Problem.NO_VIDEO -> R.string.problem_no_video
        null -> R.string.problem_network
    },
)

/** The finished file of [d] off the phone (its path, else its document). */
internal suspend fun Downloads.deleteFinished(d: DownloadEntity) {
    val f = File(d.dir, d.fileName)
    if (d.treeUri == null && f.exists()) {
        f.delete()
        storage.scan(f)
    } else {
        d.contentUri?.let {
            val uri = Uri.parse(it)
            runCatching<Unit> {
                if (DocumentsContract.isDocumentUri(context, uri)) DocumentsContract.deleteDocument(context.contentResolver, uri)
                else context.contentResolver.delete(uri, null, null)
            }
        }
    }
}

/** [edit] the row of download [id] while it doesn't run; what ran goes on after. */
private suspend fun Downloads.whileStopped(id: Long, edit: suspend (DownloadEntity) -> Unit) {
    stopped(id) {
        val d = dao.get(id) ?: return@stopped
        edit(d)
        // Its transfer left it as running: in its turn again.
        if (dao.get(id)?.state == DownloadState.RUNNING) dao.setState(id, DownloadState.QUEUED)
    }
    poke()
}

/**
 * Download [id]'s file into the folder [tree] (picked with Android's picker), its row pointing
 * there after; one still downloading goes there with what it has and goes on. Null when it
 * moved; otherwise why it stayed where it was.
 */
suspend fun Downloads.move(id: Long, tree: String): Storage.NotMoved? = withContext(Dispatchers.IO) {
    var why: Storage.NotMoved? = Storage.NotMoved.FAILED
    whileStopped(id) { d ->
        val moved = if (d.state == DownloadState.DONE) {
            storage.move(d, tree).map { saved ->
                // A document in a folder without a path: the row keeps that folder's address.
                val folder = if (saved.file == null) storage.folderAt(tree) else null
                d.copy(
                    fileName = saved.name, contentUri = saved.uri.toString(),
                    dir = saved.file?.parent ?: folder?.dir?.path ?: d.dir, treeUri = folder?.treeUri,
                )
            }
        } else {
            storage.redirect(d, tree, dao.namesInUse(storage.folderAt(tree).dir.path).map { it.lowercase() }.toSet())
        }
        moved.onSuccess { dao.upsert(it) }
        why = moved.exceptionOrNull()?.let { (it as? Storage.Moving)?.why ?: Storage.NotMoved.FAILED }
    }
    why
}

/** Download [id]'s file called [asked] from now on (its extension kept when none was typed). Null when it is; otherwise why not. */
suspend fun Downloads.rename(id: Long, asked: String): NotRenamed? = withContext(Dispatchers.IO) {
    var why: NotRenamed? = NotRenamed.FAILED
    whileStopped(id) { d ->
        val inUse = dao.namesInUse(d.dir).map { it.lowercase() }.toSet() - d.fileName.lowercase()
        val named = storage.rename(d, renamed(d.fileName, asked), inUse)
        named.onSuccess { dao.upsert(it) }
        why = named.exceptionOrNull()?.let { (it as? Unchanged)?.why ?: NotRenamed.FAILED }
    }
    why
}

/** Downloads [ids] into queue [queue], after those there ([Queues.NONE]: in none, they run as soon as they may). */
fun Downloads.setQueue(ids: List<Long>, queue: Long) = scope.launch(Dispatchers.IO) {
    if (queue == Queues.NONE) {
        ids.forEach { dao.place(it, null, 0) }
    } else {
        val there = dao.inQueue(queue).map { it.id }.filter { it !in ids }
        if (dao.runnableIn(queue) == 0) queues.addingToEmpty(queue)
        (there + ids).forEachIndexed { i, id -> dao.place(id, queue, i + 1) }
    }
    poke()
}

/** Queue [queue]'s downloads in the order of [ids]. */
fun Downloads.reorder(queue: Long, ids: List<Long>) = scope.launch(Dispatchers.IO) {
    val there = dao.inQueue(queue).map { it.id }
    (ids.filter { it in there } + there.filter { it !in ids }).forEachIndexed { i, id -> dao.place(id, queue, i + 1) }
    poke()
}

/** Download [d] once more, beside the file there is (numbered on). */
suspend fun Downloads.again(d: DownloadEntity): Added = add(
    url = d.url, title = d.title, referer = d.referer, cookies = d.cookies, duplicates = Duplicates.RENAME,
    name = d.fileName.takeIf { d.ownName || d.media != null }, userAgent = d.userAgent, queueId = d.queueId ?: Queues.NONE, page = d.page, media = d.media, privately = d.privately,
)

/**
 * Unfinished download [id] goes on from another [address] of the same file (the old one
 * expired): what is on the phone stays, and the transfer makes sure of the size before it adds
 * to it, starting over only when it is another file.
 */
fun Downloads.renewAddress(id: Long, address: String) = scope.launch(Dispatchers.IO) {
    whileStopped(id) { d ->
        if (d.state != DownloadState.DONE) {
            dao.upsert(d.copy(url = address.trim(), finalUrl = null, validator = null, error = null, retries = 0, state = DownloadState.PAUSED))
        }
    }
    resume(id).join()
}

/** [d]'s finished file's checksums; [read] is told how many bytes were read. Null: its file is gone. */
suspend fun Downloads.checksums(d: DownloadEntity, read: (Long) -> Unit): Checksums? = withContext(Dispatchers.IO) {
    val job = coroutineContext[kotlinx.coroutines.Job]
    runCatching {
        storage.open(d)?.use { input ->
            Checksums.of(input) {
                if (job?.isActive == false) throw kotlinx.coroutines.CancellationException()
                read(it)
            }
        }
    }.getOrNull()
}

/** Whether what [d] has so far is kept when it is paused: null while the server hasn't said. */
fun resumes(d: DownloadEntity): Boolean? = when {
    // A video's streams keep what they have, piece by piece.
    d.resumable || d.media != null -> true
    d.finalUrl == null && d.done == 0L -> null
    else -> false
}
