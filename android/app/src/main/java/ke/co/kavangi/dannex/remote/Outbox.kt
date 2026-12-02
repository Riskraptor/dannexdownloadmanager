package ke.co.kavangi.dannex.remote

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import java.io.File

/**
 * Links shared to a computer while it couldn't be reached (away from home, the computer
 * asleep): kept on the phone and sent, in turn, as soon as it answers, as DDM's own page does.
 */
class Outbox(private val file: File) {

    @Serializable
    data class Item(val computer: String, val share: ShareBody, val at: Long)

    private val lock = Any()
    private var items: List<Item> = load()

    fun all(): List<Item> = synchronized(lock) { items }

    fun forComputer(id: String): List<Item> = all().filter { it.computer == id }

    fun add(item: Item) = synchronized(lock) {
        items = (items + item).takeLast(MAX)
        save()
    }

    fun remove(item: Item) = synchronized(lock) {
        items = items.filterNot { it.at == item.at && it.computer == item.computer }
        save()
    }

    fun dropComputer(id: String) = synchronized(lock) {
        items = items.filterNot { it.computer == id }
        save()
    }

    private fun load(): List<Item> = runCatching {
        RemoteJson.decodeFromString(ListSerializer(Item.serializer()), file.readText())
    }.getOrDefault(emptyList())

    private fun save() {
        runCatching {
            val tmp = File(file.parentFile, file.name + ".new")
            tmp.writeText(RemoteJson.encodeToString(ListSerializer(Item.serializer()), items))
            tmp.renameTo(file)
        }
    }

    private companion object {
        const val MAX = 50
    }
}
