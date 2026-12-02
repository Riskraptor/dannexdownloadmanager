package ke.co.kavangi.dannex.data

import android.content.Context
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase

/** The phone's own lists: paired computers, downloads, torrents, where playback stopped. */
@Database(
    entities = [ComputerEntity::class, DownloadEntity::class, TorrentEntity::class, PlaybackEntity::class, UploadEntity::class],
    version = 1,
    exportSchema = true,
)
abstract class Db : RoomDatabase() {
    abstract fun computers(): ComputerDao
    abstract fun downloads(): DownloadDao
    abstract fun torrents(): TorrentDao
    abstract fun playback(): PlaybackDao
    abstract fun uploads(): UploadDao

    companion object {
        fun open(context: Context): Db =
            Room.databaseBuilder(context.applicationContext, Db::class.java, "ddm.db").build()

        /** In memory, for tests. */
        fun inMemory(context: Context): Db =
            Room.inMemoryDatabaseBuilder(context.applicationContext, Db::class.java)
                .allowMainThreadQueries()
                .build()
    }
}
