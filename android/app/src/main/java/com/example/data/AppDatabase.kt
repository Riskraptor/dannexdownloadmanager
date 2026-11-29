package com.example.data

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase

@Database(
    entities = [
        PairedComputerEntity::class,
        PhoneDownloadEntity::class,
        PlaybackHistoryEntity::class,
        TorrentRecordEntity::class
    ],
    version = 1,
    exportSchema = false
)
abstract class AppDatabase : RoomDatabase() {
    abstract fun pairedComputerDao(): PairedComputerDao
    abstract fun phoneDownloadDao(): PhoneDownloadDao
    abstract fun playbackHistoryDao(): PlaybackHistoryDao
    abstract fun torrentRecordDao(): TorrentRecordDao

    companion object {
        fun build(context: Context): AppDatabase {
            return Room.databaseBuilder(
                context.applicationContext,
                AppDatabase::class.java,
                "ddm_android.db"
            ).build()
        }
    }
}
