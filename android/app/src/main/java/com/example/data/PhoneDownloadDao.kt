package com.example.data

import androidx.room.Dao
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import kotlinx.coroutines.flow.Flow

enum class PhoneDownloadStatus {
    QUEUED,
    CONNECTING,
    DOWNLOADING,
    PAUSED,
    COMPLETED,
    FAILED,
    WAITING_WIFI
}

enum class DownloadSourceType {
    HTTP,
    SENT_FROM_DESKTOP
}

@Entity(tableName = "phone_downloads")
data class PhoneDownloadEntity(
    @PrimaryKey val id: String,
    val url: String,
    val finalUrl: String = url,
    val fileName: String,
    val title: String,
    val mimeType: String = "",
    val destinationUri: String = "",
    val localPartPath: String = "",
    val totalBytes: Long = -1L,
    val downloadedBytes: Long = 0L,
    val speedBytesPerSec: Long = 0L,
    val status: String = PhoneDownloadStatus.QUEUED.name,
    val connections: Int = 4,
    val segmentsJson: String = "[]",
    val acceptsRanges: Boolean = false,
    val etagOrLastModified: String = "",
    val cookies: String = "",
    val errorMessage: String? = null,
    val retryCount: Int = 0,
    val sourceType: String = DownloadSourceType.HTTP.name,
    val desktopId: String? = null,
    val sentId: String? = null,
    val createdAtMs: Long = System.currentTimeMillis(),
    val updatedAtMs: Long = System.currentTimeMillis()
) {
    val statusEnum: PhoneDownloadStatus
        get() = runCatching { PhoneDownloadStatus.valueOf(status) }
            .getOrDefault(PhoneDownloadStatus.QUEUED)
}

@Dao
interface PhoneDownloadDao {
    @Query("SELECT * FROM phone_downloads ORDER BY createdAtMs DESC")
    fun observeAll(): Flow<List<PhoneDownloadEntity>>

    @Query("SELECT * FROM phone_downloads WHERE id = :id LIMIT 1")
    suspend fun getById(id: String): PhoneDownloadEntity?

    @Query("SELECT * FROM phone_downloads WHERE status IN ('QUEUED', 'CONNECTING', 'DOWNLOADING', 'WAITING_WIFI') ORDER BY createdAtMs ASC")
    suspend fun getRunnableOrWaiting(): List<PhoneDownloadEntity>

    @Query("SELECT * FROM phone_downloads WHERE sentId = :sentId AND desktopId = :desktopId LIMIT 1")
    suspend fun findBySentId(desktopId: String, sentId: String): PhoneDownloadEntity?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(item: PhoneDownloadEntity)

    @Query("UPDATE phone_downloads SET status = :status, speedBytesPerSec = 0, updatedAtMs = :updatedAtMs WHERE id = :id")
    suspend fun updateStatus(id: String, status: String, updatedAtMs: Long = System.currentTimeMillis())

    @Query("UPDATE phone_downloads SET downloadedBytes = :downloaded, totalBytes = :total, speedBytesPerSec = :speed, segmentsJson = :segmentsJson, updatedAtMs = :updatedAtMs WHERE id = :id")
    suspend fun updateProgress(
        id: String,
        downloaded: Long,
        total: Long,
        speed: Long,
        segmentsJson: String,
        updatedAtMs: Long = System.currentTimeMillis()
    )

    @Query("DELETE FROM phone_downloads WHERE id = :id")
    suspend fun deleteById(id: String)
}
