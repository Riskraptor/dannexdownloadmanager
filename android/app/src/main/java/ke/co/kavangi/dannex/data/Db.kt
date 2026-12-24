package ke.co.kavangi.dannex.data

import android.content.Context
import androidx.room.AutoMigration
import androidx.room.Database
import androidx.room.Room
import androidx.room.RoomDatabase

/** The phone's own lists: paired computers, downloads and their queues, torrents, where playback stopped. */
@Database(
    entities = [ComputerEntity::class, DownloadEntity::class, TorrentEntity::class, PlaybackEntity::class, UploadEntity::class, TakenEntity::class, QueueEntity::class],
    version = 5,
    exportSchema = true,
    // 2: what each computer's outbox gave this phone (`taken`), so nothing it sends is saved twice.
    // 3: a send's checksum, its folder and the files sent with it, and whether it came damaged.
    // 4: a download's final folder apart from its part's, its part written into a picked folder,
    //    Replace, and the folder a computer sent it in.
    // 5: a download's queue and its place there, the page and the parts it is made of (a video's
    //    picture and sound), the browser it was asked with, whether a private tab gave it, and taken
    //    off the list with Undo; the queues (the main one made from Settings' hours at the first start, `queues/Queues.kt`).
    autoMigrations = [AutoMigration(from = 1, to = 2), AutoMigration(from = 2, to = 3), AutoMigration(from = 3, to = 4), AutoMigration(from = 4, to = 5)],
)
abstract class Db : RoomDatabase() {
    abstract fun computers(): ComputerDao
    abstract fun downloads(): DownloadDao
    abstract fun torrents(): TorrentDao
    abstract fun playback(): PlaybackDao
    abstract fun uploads(): UploadDao
    abstract fun taken(): TakenDao
    abstract fun queues(): QueueDao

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
