package ke.co.kavangi.dannex.browser

import android.content.Context
import androidx.room.ColumnInfo
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Index
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.Transaction
import androidx.room.Upsert
import kotlinx.coroutines.flow.Flow

/** A page opened on a day: once a day for each page, with how often and when last. */
@Entity(tableName = "history", indices = [Index(value = ["day", "url"], unique = true), Index(value = ["at"])])
data class VisitEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val url: String,
    val title: String,
    /** Its day, as a number of days (the phone's own midnight). */
    val day: Long,
    /** When it was last opened that day. */
    val at: Long,
    val count: Int = 1,
)

/** A bookmark; without an address, a folder of them. */
@Entity(tableName = "bookmarks", indices = [Index(value = ["parent"])])
data class BookmarkEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    /** The folder it is in (0: the top). */
    @ColumnInfo(defaultValue = "0") val parent: Long = 0,
    val title: String,
    val url: String? = null,
    /** Its place in its folder. */
    val position: Int = 0,
    val addedAt: Long = 0,
) {
    val isFolder: Boolean get() = url == null
}

/** What a person chose for one site (by its host, or its whole origin for what it may use). */
@Entity(tableName = "sites")
data class SiteEntity(
    @PrimaryKey val site: String,
    /** The shield is down here. */
    @ColumnInfo(defaultValue = "0") val shieldDown: Boolean = false,
    /** It is asked for its desktop pages. */
    @ColumnInfo(defaultValue = "0") val desktop: Boolean = false,
    /** Its letters' size in percent (0: as everywhere). */
    @ColumnInfo(defaultValue = "0") val textSize: Int = 0,
    /** New windows opened without a tap. */
    @ColumnInfo(defaultValue = "0") val popups: Boolean = false,
    /** null: asked each time; true, false: the answer kept. */
    val location: Boolean? = null,
    val camera: Boolean? = null,
    val microphone: Boolean? = null,
    /** Protected video: its player may ask who this phone is. */
    val protectedVideo: Boolean? = null,
) {
    /** Nothing chosen: not worth a row. */
    val plain: Boolean get() = this == SiteEntity(site)
}

/** What the shield stopped on a day. */
@Entity(tableName = "stopped")
data class StoppedEntity(@PrimaryKey val day: Long, val count: Int)

@Dao
abstract class HistoryDao {
    @Query("SELECT * FROM history ORDER BY at DESC, id DESC LIMIT :most")
    abstract fun observe(most: Int): Flow<List<VisitEntity>>

    @Query("SELECT * FROM history WHERE title LIKE '%' || :words || '%' ESCAPE '\\' OR url LIKE '%' || :words || '%' ESCAPE '\\' ORDER BY at DESC, id DESC LIMIT :most")
    abstract fun search(words: String, most: Int): Flow<List<VisitEntity>>

    /** Each page once, its visits added up: for suggestions and the sites opened most. */
    @Query(
        "SELECT url, title, MAX(at) AS at, SUM(count) AS count, 0 AS bookmark FROM history " +
            "WHERE at >= :since GROUP BY url ORDER BY count DESC, at DESC LIMIT :most",
    )
    abstract suspend fun pages(since: Long, most: Int): List<Known>

    @Query(
        "SELECT url, title, MAX(at) AS at, SUM(count) AS count, 0 AS bookmark FROM history " +
            "WHERE title LIKE '%' || :word || '%' ESCAPE '\\' OR url LIKE '%' || :word || '%' ESCAPE '\\' GROUP BY url ORDER BY at DESC LIMIT :most",
    )
    abstract suspend fun matching(word: String, most: Int): List<Known>

    @Query("UPDATE history SET at = :at, count = count + 1, title = CASE WHEN :title = '' THEN title ELSE :title END WHERE day = :day AND url = :url")
    abstract suspend fun again(url: String, title: String, day: Long, at: Long): Int

    @Insert(onConflict = OnConflictStrategy.IGNORE)
    abstract suspend fun insert(v: VisitEntity): Long

    /** Page [url] opened at [at] on [day]. */
    @Transaction
    open suspend fun visit(url: String, title: String, day: Long, at: Long) {
        if (again(url, title, day, at) == 0) insert(VisitEntity(url = url, title = title, day = day, at = at))
    }

    /** Its title, known a moment after the page. */
    @Query("UPDATE history SET title = :title WHERE day = :day AND url = :url")
    abstract suspend fun title(url: String, title: String, day: Long)

    @Query("DELETE FROM history WHERE id = :id")
    abstract suspend fun delete(id: Long)

    /** Everything opened since [since] (0: everything). */
    @Query("DELETE FROM history WHERE at >= :since")
    abstract suspend fun clearSince(since: Long)

    @Query("DELETE FROM history WHERE at < :before")
    abstract suspend fun clearBefore(before: Long)
}

@Dao
abstract class BookmarkDao {
    /** Folders first, then bookmarks, each in their order. */
    @Query("SELECT * FROM bookmarks ORDER BY url IS NOT NULL, position, id")
    abstract fun observe(): Flow<List<BookmarkEntity>>

    @Query("SELECT * FROM bookmarks ORDER BY url IS NOT NULL, position, id")
    abstract suspend fun all(): List<BookmarkEntity>

    @Query("SELECT * FROM bookmarks WHERE url = :url LIMIT 1")
    abstract suspend fun find(url: String): BookmarkEntity?

    @Query("SELECT COALESCE(MAX(position), -1) + 1 FROM bookmarks WHERE parent = :parent")
    abstract suspend fun nextPlace(parent: Long): Int

    @Insert
    abstract suspend fun insert(b: BookmarkEntity): Long

    @Upsert
    abstract suspend fun put(b: BookmarkEntity)

    @Upsert
    abstract suspend fun putAll(b: List<BookmarkEntity>)

    @Query("DELETE FROM bookmarks WHERE id IN (:ids)")
    abstract suspend fun delete(ids: List<Long>)

    /** [items] with their folders, added under [parent]; how many bookmarks that made. */
    @Transaction
    open suspend fun add(items: List<Kept>, parent: Long): Int {
        var place = nextPlace(parent)
        var made = 0
        for (k in items) {
            val id = insert(BookmarkEntity(parent = parent, title = k.title, url = k.url, position = place++, addedAt = k.addedAt))
            made += if (k.isFolder) add(k.inside, id) else 1
        }
        return made
    }

    /** [id] and everything inside it, taken out; what was removed, to put it back (Undo). */
    @Transaction
    open suspend fun remove(id: Long): List<BookmarkEntity> {
        val gone = inside(all(), id)
        // SQLite takes a limited number of values in one statement.
        gone.map { it.id }.chunked(500).forEach { delete(it) }
        return gone
    }

    companion object {
        /** [id] and all that is in it, however deep. */
        fun inside(all: List<BookmarkEntity>, id: Long): List<BookmarkEntity> {
            val by = all.groupBy { it.parent }
            val out = mutableListOf<BookmarkEntity>()
            val todo = ArrayDeque(all.filter { it.id == id })
            while (todo.isNotEmpty() && out.size <= all.size) {
                val b = todo.removeFirst()
                out += b
                if (b.isFolder) todo += by[b.id].orEmpty()
            }
            return out
        }

        /** The whole tree under [parent], as a bookmarks file holds it. */
        fun tree(all: List<BookmarkEntity>, parent: Long = 0, depth: Int = 0): List<Kept> = all.filter { it.parent == parent }.map { b ->
            Kept(b.title, b.url, b.addedAt, if (b.isFolder && depth < 24) tree(all, b.id, depth + 1) else emptyList())
        }
    }
}

@Dao
interface SiteDao {
    @Query("SELECT * FROM sites")
    fun observe(): Flow<List<SiteEntity>>

    @Upsert
    suspend fun put(s: SiteEntity)

    @Query("DELETE FROM sites WHERE site = :site")
    suspend fun delete(site: String)

    @Query("DELETE FROM sites")
    suspend fun clear()
}

@Dao
abstract class StoppedDao {
    @Query("SELECT COALESCE(SUM(count), 0) FROM stopped WHERE day > :after")
    abstract fun since(after: Long): Flow<Int>

    @Query("UPDATE stopped SET count = count + :n WHERE day = :day")
    abstract suspend fun more(day: Long, n: Int): Int

    @Insert(onConflict = OnConflictStrategy.IGNORE)
    abstract suspend fun insert(s: StoppedEntity)

    @Transaction
    open suspend fun add(day: Long, n: Int) {
        if (more(day, n) == 0) insert(StoppedEntity(day, n))
    }

    /** Days long past: only the week is told. */
    @Query("DELETE FROM stopped WHERE day < :before")
    abstract suspend fun forget(before: Long)
}

/** The browser's own lists: where the person was, what they kept, what they chose for a site. */
@Database(entities = [VisitEntity::class, BookmarkEntity::class, SiteEntity::class, StoppedEntity::class], version = 1, exportSchema = true)
abstract class BrowserDb : RoomDatabase() {
    abstract fun history(): HistoryDao
    abstract fun bookmarks(): BookmarkDao
    abstract fun sites(): SiteDao
    abstract fun stopped(): StoppedDao

    companion object {
        fun open(context: Context): BrowserDb =
            Room.databaseBuilder(context.applicationContext, BrowserDb::class.java, "browser.db").build()

        /** In memory, for tests. */
        fun inMemory(context: Context): BrowserDb =
            Room.inMemoryDatabaseBuilder(context.applicationContext, BrowserDb::class.java).allowMainThreadQueries().build()

        /** [words] for a LIKE: its own signs meant as themselves. */
        fun like(words: String): String = words.trim().replace("\\", "\\\\").replace("%", "\\%").replace("_", "\\_")
    }
}
