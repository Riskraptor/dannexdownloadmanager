package ke.co.kavangi.dannex.data

import androidx.room.Dao
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.Query
import androidx.room.Update
import androidx.room.Upsert
import kotlinx.coroutines.flow.Flow

@Dao
interface ComputerDao {
    @Query("SELECT * FROM computers ORDER BY pairedAt ASC")
    fun observe(): Flow<List<ComputerEntity>>

    @Query("SELECT * FROM computers ORDER BY pairedAt ASC")
    suspend fun all(): List<ComputerEntity>

    @Query("SELECT * FROM computers WHERE caSha256 = :id")
    suspend fun get(id: String): ComputerEntity?

    @Upsert
    suspend fun upsert(computer: ComputerEntity)

    @Query("UPDATE computers SET name = :name WHERE caSha256 = :id")
    suspend fun rename(id: String, name: String)

    @Query("UPDATE computers SET host = :host, port = :port WHERE caSha256 = :id")
    suspend fun moveTo(id: String, host: String, port: Int)

    @Query("UPDATE computers SET nodeId = :node WHERE caSha256 = :id")
    suspend fun setNode(id: String, node: String)

    @Query("UPDATE computers SET nodeSent = 1 WHERE caSha256 = :id")
    suspend fun setNodeSent(id: String)

    @Query("UPDATE computers SET lastSeen = :at WHERE caSha256 = :id")
    suspend fun seen(id: String, at: Long)

    @Query("DELETE FROM computers WHERE caSha256 = :id")
    suspend fun delete(id: String)
}

@Dao
interface DownloadDao {
    @Query("SELECT * FROM downloads ORDER BY addedAt DESC, id DESC")
    fun observe(): Flow<List<DownloadEntity>>

    @Query("SELECT * FROM downloads WHERE id = :id")
    suspend fun get(id: Long): DownloadEntity?

    /** The pages videos were saved from (a playlist says which of its videos are here). */
    @Query("SELECT DISTINCT page FROM downloads WHERE page IS NOT NULL")
    suspend fun pages(): List<String>

    @Query("SELECT id FROM downloads WHERE state != 'DONE'")
    suspend fun unfinishedIds(): List<Long>

    @Query("SELECT * FROM downloads WHERE id = :id")
    fun observeOne(id: Long): Flow<DownloadEntity?>

    /** What may run, oldest first (the queue's order). */
    @Query("SELECT * FROM downloads WHERE state IN ('QUEUED', 'RUNNING', 'WAITING') ORDER BY addedAt ASC, id ASC")
    suspend fun runnable(): List<DownloadEntity>

    /** Paused or failed ones (Resume all). */
    @Query("SELECT * FROM downloads WHERE state IN ('PAUSED', 'ERROR') ORDER BY addedAt ASC, id ASC")
    suspend fun stopped(): List<DownloadEntity>

    @Query("SELECT * FROM downloads WHERE computerId = :computer AND sentId = :sent LIMIT 1")
    suspend fun findSent(computer: String, sent: String): DownloadEntity?

    @Query("SELECT * FROM downloads WHERE computerId = :computer AND outboxId = :item LIMIT 1")
    suspend fun findOutbox(computer: String, item: String): DownloadEntity?

    /** A file computer [computer] sent, by its id: one id in its outbox and in its Send to → Phone list alike. */
    @Query("SELECT * FROM downloads WHERE computerId = :computer AND (sentId = :id OR outboxId = :id) LIMIT 1")
    suspend fun findFrom(computer: String, id: String): DownloadEntity?

    @Query("SELECT fileName FROM downloads WHERE dir = :dir AND state != 'DONE'")
    suspend fun namesInUse(dir: String): List<String>

    @Insert(onConflict = OnConflictStrategy.ABORT)
    suspend fun insert(item: DownloadEntity): Long

    @Upsert
    suspend fun upsert(item: DownloadEntity)

    @Query("UPDATE downloads SET state = :state, error = :error WHERE id = :id")
    suspend fun setState(id: Long, state: DownloadState, error: String? = null)

    @Query("UPDATE downloads SET state = 'QUEUED', error = NULL, retries = 0 WHERE state = 'RUNNING'")
    suspend fun requeueRunning()

    @Query("UPDATE downloads SET done = :done, segments = :segments WHERE id = :id")
    suspend fun saveProgress(id: Long, done: Long, segments: String)

    @Query("DELETE FROM downloads WHERE id = :id")
    suspend fun delete(id: Long)

    @Query("DELETE FROM downloads WHERE state = 'DONE'")
    suspend fun clearFinished()

    /** Finished downloads that finished before [before] leave the list (their files stay). */
    @Query("DELETE FROM downloads WHERE state = 'DONE' AND finishedAt IS NOT NULL AND finishedAt < :before")
    suspend fun clearFinishedBefore(before: Long): Int

    @Query("SELECT COUNT(*) FROM downloads WHERE state = 'DONE'")
    suspend fun finishedCount(): Int

    /** A download of [url] not finished yet, or finished with its file in [dir] under [name]. */
    @Query("SELECT * FROM downloads WHERE url = :url AND state != 'DONE' LIMIT 1")
    suspend fun unfinished(url: String): DownloadEntity?
}

@Dao
interface TorrentDao {
    @Query("SELECT * FROM torrents ORDER BY addedAt DESC")
    fun observe(): Flow<List<TorrentEntity>>

    @Query("SELECT * FROM torrents ORDER BY addedAt ASC")
    suspend fun all(): List<TorrentEntity>

    @Query("SELECT * FROM torrents WHERE infoHash = :hash")
    suspend fun get(hash: String): TorrentEntity?

    @Upsert
    suspend fun upsert(t: TorrentEntity)

    @Query("UPDATE torrents SET resumeData = :data WHERE infoHash = :hash")
    suspend fun saveResume(hash: String, data: ByteArray)

    @Query("UPDATE torrents SET paused = :paused WHERE infoHash = :hash")
    suspend fun setPaused(hash: String, paused: Boolean)

    @Query("UPDATE torrents SET wanted = :wanted WHERE infoHash = :hash")
    suspend fun setWanted(hash: String, wanted: String)

    @Query("UPDATE torrents SET finishedAt = :at WHERE infoHash = :hash AND finishedAt IS NULL")
    suspend fun finished(hash: String, at: Long)

    @Query("UPDATE torrents SET dir = :dir WHERE infoHash = :hash")
    suspend fun setDir(hash: String, dir: String)

    @Query("DELETE FROM torrents WHERE infoHash = :hash")
    suspend fun delete(hash: String)
}

@Dao
interface PlaybackDao {
    @Query("SELECT * FROM playback WHERE `key` = :key")
    suspend fun get(key: String): PlaybackEntity?

    @Query("SELECT * FROM playback ORDER BY updatedAt DESC LIMIT :limit")
    fun recent(limit: Int): Flow<List<PlaybackEntity>>

    @Upsert
    suspend fun upsert(p: PlaybackEntity)

    @Query("DELETE FROM playback WHERE `key` = :key")
    suspend fun forget(key: String)
}

@Dao
interface UploadDao {
    @Query("SELECT * FROM uploads ORDER BY addedAt DESC, id DESC")
    fun observe(): Flow<List<UploadEntity>>

    @Query("SELECT * FROM uploads WHERE id = :id")
    suspend fun get(id: Long): UploadEntity?

    @Query("SELECT * FROM uploads WHERE state IN ('QUEUED', 'RUNNING', 'WAITING') ORDER BY addedAt ASC, id ASC")
    suspend fun runnable(): List<UploadEntity>

    @Insert
    suspend fun insert(u: UploadEntity): Long

    @Upsert
    suspend fun upsert(u: UploadEntity)

    /** Its row as it is now, only while it is there: a send cancelled meanwhile stays gone. */
    @Update
    suspend fun update(u: UploadEntity): Int

    @Query("UPDATE uploads SET state = :state, error = :error WHERE id = :id")
    suspend fun setState(id: Long, state: DownloadState, error: String? = null)

    @Query("UPDATE uploads SET state = 'QUEUED' WHERE state = 'RUNNING'")
    suspend fun requeueRunning()

    /** How many files went in batch [batch] after all (some couldn't be read). */
    @Query("UPDATE uploads SET batchFiles = :n WHERE batch = :batch")
    suspend fun setBatchFiles(batch: String, n: Int)

    @Query("DELETE FROM uploads WHERE id = :id")
    suspend fun delete(id: Long)

    @Query("DELETE FROM uploads WHERE state = 'DONE'")
    suspend fun clearFinished()
}

@Dao
interface TakenDao {
    @Query("SELECT * FROM taken WHERE computer = :computer")
    suspend fun of(computer: String): List<TakenEntity>

    @Insert(onConflict = OnConflictStrategy.IGNORE)
    suspend fun add(t: TakenEntity)

    @Query("DELETE FROM taken WHERE computer = :computer AND item = :item")
    suspend fun forget(computer: String, item: String)
}
