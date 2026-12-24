package ke.co.kavangi.dannex.browser

import android.net.Uri
import ke.co.kavangi.dannex.core.Referers
import ke.co.kavangi.dannex.data.DownloadDao
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.Duplicates
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.downloads.Added
import ke.co.kavangi.dannex.downloads.Downloads
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.downloads.savedIn
import ke.co.kavangi.dannex.naming.Naming
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import java.io.FileInputStream

/** How a file of a page is to be saved, as the small sheet was answered. */
data class SaveChoice(
    val name: String,
    /** A folder picked for it alone; null: where its kind goes. */
    val folderUri: String? = null,
    val now: Boolean = true,
    val queueId: Long? = null,
    /** What to do about a file of that name already there; null: as Settings say. */
    val duplicates: Duplicates? = null,
)

/** Hands the browser's files to the Downloads list: what a site gives, and what a page made itself. */
class Saves(
    private val downloads: Downloads,
    private val storage: Storage,
    private val dao: DownloadDao,
    private val settings: () -> Settings,
    private val onMade: (id: Long, name: String, uri: Uri, savedIn: String?) -> Unit,
) {
    suspend fun save(f: PendingFile, c: SaveChoice): Added {
        if (f.made != null) return withContext(Dispatchers.IO) { put(f, f.made, c) }
        return downloads.add(
            url = f.url, title = f.title.takeUnless { f.isPrivate }, referer = f.headers.entries.firstOrNull { it.key.equals("Referer", true) }?.value ?: Referers.of(f.page, f.url),
            cookies = f.cookies, startNow = c.now, folderUri = c.folderUri, duplicates = c.duplicates, name = c.name,
            userAgent = f.userAgent, queueId = c.queueId,
            // Where it came from isn't written down for a private tab.
            page = f.page.takeUnless { f.isPrivate },
            privately = f.isPrivate,
        )
    }

    /** A file that is on the phone already: put in its folder, and in the list as a finished one. */
    private suspend fun put(f: PendingFile, made: MadeFile, c: SaveChoice): Added {
        made.want()
        if (made.state.first { it != MadeFile.State.COMING && it != MadeFile.State.WAITING } != MadeFile.State.HERE) throw java.io.IOException("the page didn't give its file")
        var name = Naming.sanitize(c.name).ifBlank { "download" }
        val folder = if (c.folderUri != null) storage.folderAt(c.folderUri) else storage.folder(settings(), name)
        var replace = false
        if (storage.taken(folder, name)) {
            when (c.duplicates ?: settings().duplicates) {
                Duplicates.ASK -> return Added.NameTaken(name, (folder.dest ?: folder.dir).name)
                Duplicates.SKIP -> return Added.Skipped(name)
                Duplicates.REPLACE -> replace = true
                Duplicates.RENAME -> Unit
            }
        }
        val inUse = dao.namesInUse(folder.dir.path).map { it.lowercase() }.toSet()
        if (!replace) name = storage.uniqueName(folder.dir, name, inUse)
        val size = made.file.length()
        val (item, part) = storage.openPart(
            DownloadEntity(
                // (A file a page made has an address of that page's: for a private tab only what it is.)
                url = if (f.isPrivate) f.url.substringBefore(':') + ":" else f.url, title = f.title.takeUnless { f.isPrivate }, fileName = name, dir = folder.dir.path, treeUri = folder.treeUri, destDir = folder.dest?.path,
                replace = replace, size = size, done = size, state = DownloadState.DONE, mime = f.mime, page = f.page.takeUnless { f.isPrivate }, privately = f.isPrivate,
            ),
            fresh = true,
        )
        val saved = try {
            part.use { p ->
                storage.reserve(item, p, size, 0)
                FileInputStream(made.file).channel.use { from ->
                    var at = 0L
                    while (at < size) at += from.transferTo(at, size - at, p.channel.position(at)).also { if (it <= 0) throw java.io.IOException("not written") }
                }
                p.channel.force(true)
            }
            storage.finish(item, inUse)
        } catch (e: Exception) {
            storage.deletePart(item)
            throw e
        }
        made.file.delete()
        val done = item.copy(
            fileName = saved.name, contentUri = saved.uri.toString(), dir = saved.file?.parent ?: item.dir, partUri = null, destDir = null,
            finishedAt = System.currentTimeMillis(),
        )
        val id = dao.insert(done)
        onMade(id, saved.name, saved.uri, downloads.savedIn(done))
        return Added.New(id)
    }
}
