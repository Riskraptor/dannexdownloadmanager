package ke.co.kavangi.dannex.video

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import java.io.File

/** What a person last saved a site's videos as. */
@Serializable
data class LastChoice(
    /** [Wanted.VIDEO] or [Wanted.SOUND]. */
    val kind: String = Wanted.VIDEO,
    val lines: Int = 0,
    val ext: String = "",
    /** Subtitles' languages. */
    val subtitles: List<String> = emptyList(),
    val at: Long = 0,
)

/**
 * The last choice for each site, so that the next video there starts with it: sites' names only,
 * on this phone, never from a private tab.
 */
class Remembered(private val file: File) {
    private val json = Json { ignoreUnknownKeys = true }
    private val kind = MapSerializer(String.serializer(), LastChoice.serializer())
    private var known: Map<String, LastChoice>? = null

    @Synchronized
    private fun all(): Map<String, LastChoice> = known ?: runCatching { json.decodeFromString(kind, file.readText()) }.getOrDefault(emptyMap()).also { known = it }

    fun of(site: String): LastChoice? = all()[site.lowercase()]

    @Synchronized
    fun keep(site: String, choice: LastChoice) =
        write((all() + (site.lowercase() to choice)).entries.sortedByDescending { it.value.at }.take(MAX).associate { it.key to it.value })

    /** Those of [since] and later (0: all). */
    @Synchronized
    fun forget(since: Long = 0) = write(all().filterValues { it.at < since })

    private fun write(next: Map<String, LastChoice>) {
        known = next
        if (next.isEmpty()) {
            file.delete()
            return
        }
        runCatching {
            val tmp = File(file.path + ".tmp")
            tmp.writeText(json.encodeToString(kind, next))
            if (!tmp.renameTo(file)) {
                file.delete()
                tmp.renameTo(file)
            }
        }
    }

    private companion object {
        const val MAX = 200
    }
}
