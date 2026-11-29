package com.example.data

import androidx.room.Dao
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import kotlinx.coroutines.flow.Flow

@Entity(tableName = "playback_history")
data class PlaybackHistoryEntity(
    @PrimaryKey val mediaKey: String,
    val title: String,
    val positionMs: Long,
    val durationMs: Long,
    val lastPlayedAtMs: Long
)

@Dao
interface PlaybackHistoryDao {
    @Query("SELECT * FROM playback_history WHERE mediaKey = :mediaKey LIMIT 1")
    suspend fun getByKey(mediaKey: String): PlaybackHistoryEntity?

    @Query("SELECT * FROM playback_history ORDER BY lastPlayedAtMs DESC")
    fun observeAll(): Flow<List<PlaybackHistoryEntity>>

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(entry: PlaybackHistoryEntity)
}

@Entity(tableName = "torrents")
data class TorrentRecordEntity(
    @PrimaryKey val infoHash: String,
    val name: String,
    val sourceUri: String,
    val torrentBytesBase64: String = "",
    val saveDir: String,
    val totalBytes: Long = 0L,
    val downloadedBytes: Long = 0L,
    val downloadRate: Long = 0L,
    val uploadRate: Long = 0L,
    val seeds: Int = 0,
    val peers: Int = 0,
    val status: String = "DOWNLOADING_METADATA",
    val filesJson: String = "[]",
    val errorMessage: String? = null,
    val createdAtMs: Long = System.currentTimeMillis(),
    val updatedAtMs: Long = System.currentTimeMillis()
)

@Dao
interface TorrentRecordDao {
    @Query("SELECT * FROM torrents ORDER BY createdAtMs DESC")
    fun observeAll(): Flow<List<TorrentRecordEntity>>

    @Query("SELECT * FROM torrents WHERE infoHash = :infoHash LIMIT 1")
    suspend fun getByHash(infoHash: String): TorrentRecordEntity?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(record: TorrentRecordEntity)

    @Query("DELETE FROM torrents WHERE infoHash = :infoHash")
    suspend fun deleteByHash(infoHash: String)
}
