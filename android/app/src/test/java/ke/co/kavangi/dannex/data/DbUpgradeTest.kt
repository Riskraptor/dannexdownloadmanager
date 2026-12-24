package ke.co.kavangi.dannex.data

import android.app.Application
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import androidx.sqlite.db.SupportSQLiteDatabase
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.queues.Queues
import ke.co.kavangi.dannex.queues.Timetable
import ke.co.kavangi.dannex.queues.timetable
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/**
 * A phone updated from Dannex 2.4.5 (its database's version 4), or from an older one, keeps all its
 * lists. Each old database is made exactly as that version made it, from the schema Room exported
 * for it (`schemas/`, the same files as at the tag v2.4.5), filled in every column, then opened by
 * this version's [Db] as the app opens it: every row and value is still there, and the new columns
 * hold their defaults.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class DbUpgradeTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()
    private val file: File = context.getDatabasePath(NAME)
    private var opened: Db? = null

    @After
    fun down() {
        opened?.close()
        SQLiteDatabase.deleteDatabase(file)
    }

    private class Column(val name: String, val affinity: String, val notNull: Boolean, val default: Any?)

    private class Table(val name: String, val columns: List<Column>, val sql: List<String>)

    private fun schema(version: Int): JsonObject {
        // Gradle runs the tests from the module's folder.
        val f = File("schemas/ke.co.kavangi.dannex.data.Db/$version.json")
        assertTrue("the exported schema ${f.absolutePath}", f.isFile)
        return Json.parseToJsonElement(f.readText()).jsonObject["database"]!!.jsonObject
    }

    private fun tables(version: Int): Map<String, Table> = schema(version)["entities"]!!.jsonArray.associate { e ->
        val o = e.jsonObject
        val name = o["tableName"]!!.jsonPrimitive.content
        val columns = o["fields"]!!.jsonArray.map { f ->
            val c = f.jsonObject
            Column(
                c["columnName"]!!.jsonPrimitive.content,
                c["affinity"]!!.jsonPrimitive.content,
                c["notNull"]?.jsonPrimitive?.boolean ?: false,
                c["defaultValue"]?.jsonPrimitive?.content?.let(::sqlValue),
            )
        }
        val indices = o["indices"]?.jsonArray.orEmpty().map { it.jsonObject["createSql"]!!.jsonPrimitive.content }
        name to Table(name, columns, (listOf(o["createSql"]!!.jsonPrimitive.content) + indices).map { it.replace("\${TABLE_NAME}", name) })
    }

    /** A column's default as SQLite gives it back. */
    private fun sqlValue(default: String): Any = if (default.startsWith("'")) default.trim('\'') else default.toLongOrNull() ?: default.toDouble()

    /** A value as a column holds it (Room writes a Boolean as 0 or 1 and an enum by its name). */
    private fun plain(v: Any?): Any? = when (v) {
        null -> null
        is Boolean -> if (v) 1L else 0L
        is Int -> v.toLong()
        is Long, is String, is Double -> v
        is Enum<*> -> v.name
        is ByteArray -> v.toList()
        else -> error("no column holds a ${v::class}")
    }

    /** [e]'s values in [t]'s columns: what that version's Room wrote for it. */
    private fun row(e: Any, t: Table): Map<String, Any?> = t.columns.associate { c ->
        c.name to plain(e.javaClass.getDeclaredField(c.name).apply { isAccessible = true }.get(e))
    }

    /** The database [version] made, with [rows] in it, where the app keeps it. */
    private fun make(version: Int, rows: Map<String, List<Map<String, Any?>>>) {
        val tables = tables(version)
        assertEquals("a row in every table", tables.keys, rows.keys)
        file.parentFile?.mkdirs()
        SQLiteDatabase.openOrCreateDatabase(file, null).use { sql ->
            tables.values.forEach { t -> t.sql.forEach(sql::execSQL) }
            schema(version)["setupQueries"]!!.jsonArray.forEach { sql.execSQL(it.jsonPrimitive.content) }
            for ((name, list) in rows) {
                val t = tables.getValue(name)
                for (c in t.columns) assertTrue("$name.${c.name} has a value in the sample", list.any { it[c.name] != null })
                for (r in list) {
                    assertEquals("$name: every column", t.columns.map { it.name }.toSet(), r.keys)
                    sql.insertOrThrow(name, null, ContentValues().apply { r.forEach { (k, v) -> set(k, v) } })
                }
            }
            sql.version = version
        }
    }

    private fun ContentValues.set(k: String, v: Any?) = when (v) {
        null -> putNull(k)
        is Long -> put(k, v)
        is String -> put(k, v)
        is Double -> put(k, v)
        is List<*> -> put(k, ByteArray(v.size) { v[it] as Byte })
        else -> error("$k: ${v::class}")
    }

    private fun rows(sql: SupportSQLiteDatabase, table: String): List<Map<String, Any?>> =
        sql.query("SELECT * FROM `$table` ORDER BY rowid").use { c ->
            buildList {
                while (c.moveToNext()) {
                    add(
                        (0 until c.columnCount).associate { i ->
                            c.getColumnName(i) to when (c.getType(i)) {
                                Cursor.FIELD_TYPE_NULL -> null
                                Cursor.FIELD_TYPE_INTEGER -> c.getLong(i)
                                Cursor.FIELD_TYPE_FLOAT -> c.getDouble(i)
                                Cursor.FIELD_TYPE_BLOB -> c.getBlob(i).toList()
                                else -> c.getString(i)
                            }
                        },
                    )
                }
            }
        }

    /** Opened as the app opens it; its first query takes it up to this version. */
    private fun open(): Db = Db.open(context).also {
        opened = it
        runBlocking { it.computers().all() }
    }

    /** Every row [before] held in version [from] is there, every value as it was, the new columns at their defaults. */
    private fun assertKept(db: Db, from: Int, before: Map<String, List<Map<String, Any?>>>) {
        val latest = schema(LATEST)
        val sql = db.openHelper.readableDatabase
        assertEquals(LATEST, sql.version)
        sql.query("SELECT identity_hash FROM room_master_table").use { c ->
            assertTrue(c.moveToFirst())
            assertEquals(latest["identityHash"]!!.jsonPrimitive.content, c.getString(0))
        }
        val now = tables(LATEST)
        val old = tables(from)
        for (t in old.values) {
            val kept = now[t.name]?.columns?.map { it.name }.orEmpty()
            t.columns.forEach { c -> assertTrue("${t.name}.${c.name} is still a column", c.name in kept) }
        }
        for (t in now.values) {
            val had = before[t.name].orEmpty()
            val got = rows(sql, t.name)
            assertEquals("${t.name}: its rows", had.size, got.size)
            val olds = old[t.name]?.columns?.map { it.name }.orEmpty().toSet()
            had.zip(got).forEachIndexed { i, (h, g) ->
                for (c in t.columns) {
                    val wanted = if (c.name in olds) h[c.name] else c.default
                    assertEquals("${t.name} row $i, ${c.name}", wanted, g[c.name])
                }
            }
        }
    }

    // ---- What a phone with Dannex 2.4.5 holds ----

    private val ca = "ab".repeat(32)
    private val computer = ComputerEntity(
        caSha256 = ca, name = "Study PC", host = "192.168.1.20", port = 47800, caDer = byteArrayOf(48, -126, 1, 10, 2),
        deviceId = "phone-7f3a", tokenCipher = "c2VjcmV0LXRva2Vu", tokenIv = "aXYtMTI=", pairedAt = 1_765_000_000_000,
        lastSeen = 1_766_000_000_000, nodeId = "node-ab12", computerId = "pc-1", nodeSent = true,
    )
    private val waiting = DownloadEntity(
        id = 1, url = "https://example.org/files/big.iso", finalUrl = "https://cdn.example.org/big.iso", referer = "https://example.org/files",
        cookies = "session=1", title = "Big file", fileName = "big.iso", dir = "/storage/emulated/0/Download/Dannex",
        treeUri = "content://com.android.externalstorage.documents/tree/primary%3ADDM", size = 4_000_000_000, done = 1_234_567,
        state = DownloadState.WAITING, error = "wait-schedule", segments = """[{"start":0,"end":1999999999,"done":1234567}]""",
        validator = "\"etag-1\"", resumable = true, mime = "application/octet-stream", addedAt = 1_766_100_000_000,
        retries = 2, destDir = "/storage/emulated/0/Movies/Dannex", partUri = "content://com.android.externalstorage.documents/document/primary%3ADDM%2Fbig.iso.ddm.part",
    )
    private val sent = DownloadEntity(
        id = 2, url = "https://192.168.1.20:47800/api/outbox/out-3", fileName = "Photo 1.jpg", dir = "/storage/emulated/0/Pictures/Dannex",
        size = 2_048_000, done = 2_048_000, state = DownloadState.DONE, segments = "[]", mime = "image/jpeg", addedAt = 1_766_100_100_000,
        finishedAt = 1_766_100_200_000, computerId = ca, sentId = "offer-9", contentUri = "content://media/external/images/media/42",
        outboxId = "out-3", replace = true, subfolder = "Photos/2024",
    )
    private val paused = DownloadEntity(
        id = 3, url = "https://example.org/song.mp3", fileName = "song.mp3", dir = "/storage/emulated/0/Music/Dannex",
        state = DownloadState.PAUSED, addedAt = 1_766_100_300_000,
    )
    private val torrent = TorrentEntity(
        infoHash = "cd".repeat(20), name = "Open film", magnet = "magnet:?xt=urn:btih:${"cd".repeat(20)}", metadata = byteArrayOf(100, 52, 58, 105),
        resumeData = byteArrayOf(100, 101, 0, -1), dir = "/storage/emulated/0/Download/Dannex", paused = true, wanted = "101",
        addedAt = 1_766_000_500_000, finishedAt = 1_766_000_900_000,
    )
    private val playback = PlaybackEntity("content://media/external/video/media/12", "Open film", 61_000, 5_400_000, 1_766_001_000_000)
    private val upload = UploadEntity(
        id = 1, computerId = ca, uri = "content://media/external/file/77", name = "Trip.mp4", size = 123_456_789, mime = "video/mp4",
        remoteId = "r-9", sent = 5_000, state = DownloadState.RUNNING, error = "timeout", copy = true, addedAt = 1_766_002_000_000,
        finishedAt = 1_766_002_500_000, savedIn = "D:\\Downloads", sha256 = "0f".repeat(32), folder = "Trip/Day 1", batch = "b-1",
        batchFiles = 3, damaged = 1,
    )
    private val taken = TakenEntity(ca, "out-3", 1_766_100_200_000)

    private fun phone245(): Map<String, List<Map<String, Any?>>> {
        val t = tables(V2_4_5)
        fun of(table: String, vararg e: Any) = table to e.map { row(it, t.getValue(table)) }
        return mapOf(
            of("computers", computer), of("downloads", waiting, sent, paused), of("torrents", torrent),
            of("playback", playback), of("uploads", upload), of("taken", taken),
        )
    }

    @Test
    fun a_phone_with_dannex_2_4_5_keeps_every_row_and_value() {
        val before = phone245()
        make(V2_4_5, before)
        assertKept(open(), V2_4_5, before)
    }

    @Test
    fun what_2_4_5_saved_reads_as_it_was_and_waits_in_the_main_queue() = runBlocking {
        make(V2_4_5, phone245())
        val db = open()
        val c = db.computers().get(ca)!!
        assertEquals(computer, c)
        assertArrayEquals(computer.caDer, c.caDer)
        assertEquals(listOf(computer.tokenIv, computer.pairedAt), listOf(c.tokenIv, c.pairedAt))
        // New columns read as a new download has them: in no queue, on the list, named by the server.
        assertEquals(listOf(waiting, sent, paused), listOf(1L, 2L, 3L).map { db.downloads().get(it) })
        val t = db.torrents().get(torrent.infoHash)!!
        assertEquals(torrent, t)
        assertArrayEquals(torrent.metadata, t.metadata)
        assertArrayEquals(torrent.resumeData, t.resumeData)
        assertEquals(listOf(torrent.magnet, torrent.addedAt), listOf(t.magnet, t.addedAt))
        assertEquals(playback, db.playback().get(playback.key))
        assertEquals(upload, db.uploads().get(1))
        assertEquals(listOf(taken), db.taken().of(ca))
        assertEquals(emptyList<QueueEntity>(), db.queues().all())

        // The first start: 2.4.5's allowed hours become the main queue's, and what waited for them still does.
        val queues = Queues(db.queues(), db.downloads())
        queues.prepare(Settings(scheduleOn = true, scheduleStart = 23 * 60, scheduleEnd = 6 * 60, scheduleDays = Days.WEEKDAYS))
        assertEquals(Timetable(23 * 60, 6 * 60, Days.WEEKDAYS), queues.main.timetable)
        assertEquals(listOf(QueueEntity.MAIN, null, QueueEntity.MAIN), listOf(1L, 2L, 3L).map { db.downloads().get(it)!!.queueId })
        assertEquals(listOf(waiting.id, paused.id), db.downloads().inQueue(QueueEntity.MAIN).map { it.id })
    }

    /** Someone who skipped updates: each older version's database comes up to this one as well. */
    @Test
    fun older_databases_come_up_too() {
        for (version in 1 until LATEST) {
            val before = tables(version).values.associate { t -> t.name to (1..2).map { n -> t.columns.associate { c -> c.name to made(t.name, c, n) } } }
            make(version, before)
            val db = open()
            assertKept(db, version, before)
            db.close()
            opened = null
            SQLiteDatabase.deleteDatabase(file)
        }
    }

    /** A value for any column: the second row leaves every column that may be empty empty. */
    private fun made(table: String, c: Column, n: Int): Any? = when {
        n == 2 && !c.notNull -> null
        c.name == "state" -> DownloadState.PAUSED.name
        c.affinity == "INTEGER" -> 1_000L * n + c.name.length
        c.affinity == "BLOB" -> listOf<Byte>(1, 2, n.toByte())
        c.affinity == "REAL" -> n + 0.5
        else -> "$table.${c.name}.$n"
    }

    /**
     * Going back to an older Dannex: its Room finds a newer database than it knows and won't open
     * it, rather than wiping it (no destructive fallback); the lists are still there for this
     * version once it is installed again.
     */
    @Test
    fun a_database_newer_than_this_version_is_refused_and_left_as_it_is() {
        val before = tables(LATEST).values.associate { t -> t.name to (1..2).map { n -> t.columns.associate { c -> c.name to made(t.name, c, n) } } }
        make(LATEST, before)
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READWRITE).use { it.version = LATEST + 1 }
        val db = Db.open(context)
        opened = db
        val e = runCatching { runBlocking { db.computers().all() } }.exceptionOrNull()
        val said = generateSequence(e) { it.cause }.mapNotNull { it.message }.joinToString(" / ")
        assertTrue("refused: $said", "migration from ${LATEST + 1} to $LATEST" in said.lowercase())
        db.close()
        opened = null
        SQLiteDatabase.openDatabase(file.path, null, SQLiteDatabase.OPEN_READONLY).use { sql ->
            assertEquals(LATEST + 1, sql.version)
            for ((table, list) in before) {
                sql.rawQuery("SELECT COUNT(*) FROM `$table`", null).use { c ->
                    assertTrue(c.moveToFirst())
                    assertEquals(table, list.size, c.getInt(0))
                }
            }
        }
    }

    private companion object {
        const val NAME = "ddm.db"

        /** Dannex 2.4.5's database version. */
        const val V2_4_5 = 4

        /** This version's: the newest schema Room exported for [Db]. */
        val LATEST: Int = File("schemas/ke.co.kavangi.dannex.data.Db").list().orEmpty().mapNotNull { it.removeSuffix(".json").toIntOrNull() }.max()
    }
}
