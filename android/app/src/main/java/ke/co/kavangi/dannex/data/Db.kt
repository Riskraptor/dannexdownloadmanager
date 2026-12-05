package ke.co.kavangi.dannex.data

import android.content.Context
import androidx.room.AutoMigration
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase

/** The phone's own lists: paired computers, downloads, torrents, where playback stopped. */
@Database(
    entities = [ComputerEntity::class, DownloadEntity::class, TorrentEntity::class, PlaybackEntity::class, UploadEntity::class, TakenEntity::class],
    version = 3,
    exportSchema = true,
    // 2: what each computer's outbox gave this phone (`taken`), so nothing it sends is saved twice.
    // 3: a send's checksum, its folder and the files sent with it, and whether it came damaged.
    autoMigrations = [AutoMigration(from = 1, to = 2), AutoMigration(from = 2, to = 3)],
)
abstract class Db : RoomDatabase() {
    abstract fun computers(): ComputerDao
    abstract fun downloads(): DownloadDao
    abstract fun torrents(): TorrentDao
    abstract fun playback(): PlaybackDao
    abstract fun uploads(): UploadDao
    abstract fun taken(): TakenDao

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
