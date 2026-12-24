package ke.co.kavangi.dannex.data

import androidx.room.ColumnInfo
import androidx.room.Dao
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Upsert
import kotlinx.coroutines.flow.Flow

/** Over which networks a queue's downloads go. */
enum class QueueNetwork {
    /** As Settings → Network says. */
    SETTINGS,
    WIFI,
    ANY,
}

/** What happens once a queue's last download has ended. */
enum class WhenDone {
    NOTHING,
    NOTIFY,

    /** Everything else the app transfers is paused (and the person told). */
    STOP_ALL,
}

/** Whether the person set a queue's timetable aside, until its next start. */
enum class QueueRun {
    TIMETABLE,

    /** "Start now": it runs before its hour. */
    STARTED,

    /** "Stop": it rests though its hours are open (one without hours: until Start now). */
    STOPPED,
}

/**
 * A named queue of the phone's downloads: when it runs, how many of its files at once, how fast,
 * over which networks. A download is in one queue or in none (it then runs as soon as it may).
 * The first one, [MAIN], is always there: it is what new downloads go to, and it took over the
 * allowed hours that Settings had before there were queues.
 */
@Entity(tableName = "queues")
data class QueueEntity(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    /** As the person calls it; empty for [MAIN] until it is renamed (shown in the app's language). */
    val name: String,
    /** Its place among the queues: the earlier one's downloads take the shared places first. */
    @ColumnInfo(defaultValue = "0") val position: Int = 0,
    /** It starts by itself at [startMinute] on [days]; otherwise it runs whenever it may. */
    @ColumnInfo(defaultValue = "0") val timed: Boolean = false,
    /** Minutes of the day. */
    @ColumnInfo(defaultValue = "60") val startMinute: Int = 60,
    /** It stops at [stopMinute] (the next day's, when that comes first); otherwise it runs until its list is done. */
    @ColumnInfo(defaultValue = "0") val stops: Boolean = false,
    @ColumnInfo(defaultValue = "420") val stopMinute: Int = 7 * 60,
    /** The days it starts on ([Days]). */
    @ColumnInfo(defaultValue = "127") val days: Int = Days.ALL,
    /** Files of it at once; 0: it shares Settings' number with the other downloads. */
    @ColumnInfo(defaultValue = "0") val atOnce: Int = 0,
    /** KB/s for all of it together; 0: no limit of its own. */
    @ColumnInfo(defaultValue = "0") val limitKbps: Int = 0,
    /** Times a failed download is tried again; -1: as Settings says. */
    @ColumnInfo(defaultValue = "-1") val tries: Int = AS_SETTINGS,
    @ColumnInfo(defaultValue = "SETTINGS") val network: QueueNetwork = QueueNetwork.SETTINGS,
    /** Only while the phone charges. */
    @ColumnInfo(defaultValue = "0") val charging: Boolean = false,
    @ColumnInfo(defaultValue = "NOTHING") val whenDone: WhenDone = WhenDone.NOTHING,
    /** Start now and Stop, and when they were tapped. */
    @ColumnInfo(defaultValue = "TIMETABLE") val run: QueueRun = QueueRun.TIMETABLE,
    @ColumnInfo(defaultValue = "0") val runAt: Long = 0,
    /** When its first download started since it last had nothing left; null while it has none. */
    val beganAt: Long? = null,
    /** When it last had nothing left: one without a stop then rests until its next start. */
    @ColumnInfo(defaultValue = "0") val doneAt: Long = 0,
) {
    companion object {
        /** The main queue's id. */
        const val MAIN = 1L

        /** [tries]: Settings' number. */
        const val AS_SETTINGS = -1

        /** The most files of one queue at once. */
        const val MAX_AT_ONCE = 6

        /** The main queue as a new phone has it: no hours, Settings' numbers. */
        fun main() = QueueEntity(id = MAIN, name = "")
    }
}

@Dao
interface QueueDao {
    @Query("SELECT * FROM queues ORDER BY position ASC, id ASC")
    fun observe(): Flow<List<QueueEntity>>

    @Query("SELECT * FROM queues ORDER BY position ASC, id ASC")
    suspend fun all(): List<QueueEntity>

    @Query("SELECT * FROM queues WHERE id = :id")
    suspend fun get(id: Long): QueueEntity?

    @Insert
    suspend fun insert(q: QueueEntity): Long

    @Upsert
    suspend fun upsert(q: QueueEntity)

    @Query("DELETE FROM queues WHERE id = :id")
    suspend fun delete(id: Long)
}

/** Files and bytes a queue's run brought. */
data class QueueTally(val files: Int, val bytes: Long)
