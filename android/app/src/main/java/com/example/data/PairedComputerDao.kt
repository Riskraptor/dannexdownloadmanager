package com.example.data

import androidx.room.Dao
import androidx.room.Entity
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import kotlinx.coroutines.flow.Flow

@Entity(tableName = "paired_computers")
data class PairedComputerEntity(
    @PrimaryKey val id: String,
    val name: String,
    val host: String,
    val port: Int,
    val caCertBase64: String,
    val caSha256: String,
    val encryptedTokenBase64: String,
    val tokenIvBase64: String,
    val lastSeenMs: Long,
    val createdAtMs: Long
)

@Dao
interface PairedComputerDao {
    @Query("SELECT * FROM paired_computers ORDER BY lastSeenMs DESC, createdAtMs DESC")
    fun observeAll(): Flow<List<PairedComputerEntity>>

    @Query("SELECT * FROM paired_computers ORDER BY lastSeenMs DESC, createdAtMs DESC")
    suspend fun getAll(): List<PairedComputerEntity>

    @Query("SELECT * FROM paired_computers WHERE id = :id LIMIT 1")
    suspend fun getById(id: String): PairedComputerEntity?

    @Insert(onConflict = OnConflictStrategy.REPLACE)
    suspend fun upsert(computer: PairedComputerEntity)

    @Query("UPDATE paired_computers SET name = :name WHERE id = :id")
    suspend fun rename(id: String, name: String)

    @Query("UPDATE paired_computers SET host = :host, port = :port, lastSeenMs = :seenAtMs WHERE id = :id")
    suspend fun updateEndpoint(id: String, host: String, port: Int, seenAtMs: Long)

    @Query("DELETE FROM paired_computers WHERE id = :id")
    suspend fun deleteById(id: String)
}
