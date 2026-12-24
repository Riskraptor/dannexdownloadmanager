package ke.co.kavangi.dannex.core

import java.io.File

/**
 * Settings → Privacy and data → Temporary files: what DDM keeps in its cache that nothing needs
 * any more. Kept: the torrent engine's own files, the browser's, an update being fetched or ready to install,
 * and copies of shared files still waiting to be sent to a computer ([inUse]); everything else
 * in the cache (old reports, copies whose send was removed, leftovers) can go.
 */
object Caches {
    /** Folders of the cache that are DDM's own working space, never cleared here. */
    val KEEP = setOf("torrents", "browser", "WebView")

    /** The cache's files that can be deleted: [keep] folders aside, and in `uploads` the copies not [inUse]. */
    fun clearable(cacheDir: File, inUse: Set<String>, keep: Set<String> = KEEP): List<File> {
        val out = mutableListOf<File>()
        for (f in cacheDir.listFiles().orEmpty()) {
            when {
                f.name in keep -> Unit
                f.name == "uploads" && f.isDirectory -> f.listFiles().orEmpty().filterTo(out) { it.absolutePath !in inUse }
                else -> out += f
            }
        }
        return out
    }

    /** Bytes in [files] (folders counted with all they hold). */
    fun size(files: List<File>): Long = files.sumOf { f -> if (f.isDirectory) f.walkBottomUp().filter { it.isFile }.sumOf { it.length() } else f.length() }

    /** Delete [files]; the bytes freed. */
    fun clear(files: List<File>): Long {
        var freed = 0L
        for (f in files) {
            val n = size(listOf(f))
            if (if (f.isDirectory) f.deleteRecursively() else f.delete()) freed += n
        }
        return freed
    }
}
