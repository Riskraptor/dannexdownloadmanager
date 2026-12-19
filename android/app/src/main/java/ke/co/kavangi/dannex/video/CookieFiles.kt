package ke.co.kavangi.dannex.video

import java.io.File
import java.io.IOException
import java.util.Collections
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * The browser's cookies lent to a look, as the file the page reader takes them from: one for each
 * look, gone when it ends. One whose look never ended (Android stopped the app in the middle) is
 * cleared at the app's next start, and when the person has sites forgotten.
 */
class CookieFiles(private val dir: File) {
    /** Those of looks under way: theirs to take away. */
    private val lent: MutableSet<String> = Collections.newSetFromMap(ConcurrentHashMap())

    fun lend(text: String): File {
        dir.mkdirs()
        val f = File(dir, PREFIX + UUID.randomUUID())
        lent += f.name
        try {
            f.writeText(text)
        } catch (e: IOException) {
            back(f)
            throw e
        }
        return f
    }

    fun back(f: File) {
        f.delete()
        lent -= f.name
    }

    /** Every one no look is using now. */
    fun clear() {
        dir.listFiles()?.filter { it.name.startsWith(PREFIX) && it.name !in lent }?.forEach { it.delete() }
    }

    internal companion object {
        const val PREFIX = "c-"
    }
}
