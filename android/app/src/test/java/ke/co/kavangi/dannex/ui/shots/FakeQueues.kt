package ke.co.kavangi.dannex.ui.shots

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.QueueNetwork
import ke.co.kavangi.dannex.data.WhenDone
import ke.co.kavangi.dannex.downloads.Hold
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.downloads.Problem
import ke.co.kavangi.dannex.downloads.Segment
import ke.co.kavangi.dannex.queues.NextUp
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.ui.phone.Entry
import ke.co.kavangi.dannex.ui.phone.PhoneUi
import ke.co.kavangi.dannex.ui.phone.Totals
import ke.co.kavangi.dannex.ui.phone.counts
import ke.co.kavangi.dannex.ui.queues.QueueView
import java.util.Calendar
import kotlin.math.sin

/** Made-up queues and what is in them, as they stand at half past four in the afternoon of today. */
object FakeQueues {
    private const val MB = 1L shl 20
    private val afternoon: Calendar = Calendar.getInstance().apply {
        set(Calendar.HOUR_OF_DAY, 16)
        set(Calendar.MINUTE, 30)
        set(Calendar.SECOND, 0)
        set(Calendar.MILLISECOND, 0)
    }
    val now: Long = afternoon.timeInMillis

    private fun hour(day: Int, h: Int) = (afternoon.clone() as Calendar).apply {
        add(Calendar.DAY_OF_MONTH, day)
        set(Calendar.HOUR_OF_DAY, h)
        set(Calendar.MINUTE, 0)
    }.timeInMillis

    val night = QueueEntity(id = 2, name = "Night", position = 1, timed = true, startMinute = 60, stops = true, stopMinute = 7 * 60, atOnce = 2, network = QueueNetwork.WIFI, charging = true, whenDone = WhenDone.NOTIFY)
    private val lectures = QueueEntity(id = 3, name = "Lectures", position = 2, timed = true, startMinute = 14 * 60, days = Days.WEEKDAYS, limitKbps = 1024)
    private val big = QueueEntity(id = 4, name = "Big files", position = 3, network = QueueNetwork.WIFI)

    private fun d(
        id: Long, name: String, state: DownloadState, size: Long, done: Long = size, error: String? = null, from: String? = null, ago: Int = 0,
        queue: Long? = null, finished: Long? = null, url: String = "https://download.example.org/open/$name",
    ) = DownloadEntity(
        id = id, url = url, fileName = name, dir = "/storage/emulated/0/Download/Dannex", size = size, done = done, state = state, error = error,
        addedAt = now - ago * 60_000L, computerId = from, queueId = queue, finishedAt = finished, resumable = true,
    )

    /** A film on eight connections, each part some way on. */
    val film: Entry.Download = run {
        val size = 691 * MB
        val part = size / 8
        val shares = listOf(1f, 0.82f, 0.74f, 0.66f, 0.91f, 0.38f, 0.52f, 0.17f)
        val parts = shares.mapIndexed { i, s -> Segment(i * part, if (i == 7) size - 1 else (i + 1) * part - 1, (part * s).toLong()) }
        val done = parts.sumOf { it.done }
        Entry.Download(d(1, "Big_Buck_Bunny_1080p.mp4", DownloadState.RUNNING, size, done, ago = 3), Live(done, size, (3.4 * MB).toLong(), 7, parts = parts))
    }

    val downloads: List<Entry> = listOf(
        film,
        FakeData.downloads[1].let { (it as Entry.Torrent).copy(t = it.t.copy(addedAt = now - 5 * 60_000)) },
        Entry.Download(d(3, "ubuntu-24.04-desktop-amd64.iso", DownloadState.WAITING, 5_900 * MB, 0, error = Hold.SCHEDULE.code, ago = 20, queue = 2), null),
        Entry.Download(d(4, "Annual report 2025.pdf", DownloadState.PAUSED, 18 * MB, 7 * MB, ago = 31), null),
        Entry.Download(d(5, "fdroid-1.21.apk", DownloadState.ERROR, 12 * MB, 3 * MB, error = Problem.GONE.code, ago = 45), null),
        Entry.Download(d(6, "Kenyan jazz session.mp3", DownloadState.DONE, 9 * MB, from = "a1", ago = 130, finished = now - 128 * 60_000), null),
        Entry.Download(d(7, "Blender Studio – Charge (2022) 4K.webm", DownloadState.DONE, 412 * MB, ago = 190, finished = now - 170 * 60_000), null),
        Entry.Download(d(8, "lake-at-dawn.jpg", DownloadState.DONE, 6 * MB, ago = 24 * 60, finished = now - 23 * 60 * 60_000L), null),
        Entry.Download(d(9, "holiday-photos.zip", DownloadState.DONE, 240 * MB, ago = 25 * 60, finished = now - 24 * 60 * 60_000L), null),
    )

    fun of(id: Long): Entry.Download = downloads.first { it.key == "d$id" } as Entry.Download

    val next = NextUp(night, hour(1, 1), 1)

    fun ui(entries: List<Entry> = downloads) = PhoneUi(
        entries = entries, all = entries.size, counts = counts(entries), totals = Totals.of(entries),
        next = next.takeIf { entries.any { (it as? Entry.Download)?.d?.error == Hold.SCHEDULE.code } }, nextSize = 5_900 * MB,
    )

    /** A minute of speeds: a start, a steady stretch with its waves, a dip, on again. */
    val speeds: List<Long> = List(96) { i ->
        val base = when {
            i < 12 -> i / 12f
            i in 58..64 -> 0.45f
            else -> 1f
        }
        (3.6 * MB * base * (0.9 + 0.07 * sin(i / 3.0) + 0.04 * sin(i / 1.3))).toLong()
    }

    private val inNight = listOf(
        of(3).d,
        d(21, "Cosmos_Laundromat_2160p.mkv", DownloadState.WAITING, 2_300 * MB, 800 * MB, error = Hold.SCHEDULE.code, queue = 2),
        d(22, "openstreetmap-kenya.pbf", DownloadState.PAUSED, 310 * MB, 120 * MB, queue = 2),
    )

    val views: List<QueueView> = (16 * 60 + 30).let { minute ->
        listOf(
            QueueView(QueueEntity.main(), Standing.Open(), listOf(film.d, of(4).d, of(5).d), minute),
            QueueView(night, Standing.Closed(hour(1, 1)), inNight, minute),
            QueueView(lectures, Standing.Open(), listOf(d(31, "Lecture 07 – Orbits.mp4", DownloadState.RUNNING, 640 * MB, 200 * MB, queue = 3)), minute),
            QueueView(big, Standing.Stopped(null), emptyList(), minute),
        )
    }

    /** Drawn here, so nobody's picture is in the pictures: a hill at night, a lake at dawn. */
    fun picture(d: DownloadEntity, px: Int): ImageBitmap? {
        val (high, low, hill) = when (d.id) {
            7L -> Triple(0xFF15233F.toInt(), 0xFFB5563C.toInt(), 0xFF0B1220.toInt())
            8L -> Triple(0xFF7FB4D8.toInt(), 0xFFF6C58E.toInt(), 0xFF2F5D62.toInt())
            else -> return null
        }
        if (d.state != DownloadState.DONE) return null
        val b = Bitmap.createBitmap(px, px, Bitmap.Config.ARGB_8888)
        val s = px.toFloat()
        Canvas(b).apply {
            drawRect(0f, 0f, s, s, Paint().apply { shader = LinearGradient(0f, 0f, 0f, s, high, low, Shader.TileMode.CLAMP) })
            drawCircle(s * 0.68f, s * 0.42f, s * 0.11f, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFFFF1D6.toInt() })
            drawPath(
                Path().apply {
                    moveTo(0f, s)
                    lineTo(0f, s * 0.72f)
                    quadTo(s * 0.3f, s * 0.46f, s * 0.58f, s * 0.74f)
                    quadTo(s * 0.8f, s * 0.6f, s, s * 0.7f)
                    lineTo(s, s)
                    close()
                },
                Paint(Paint.ANTI_ALIAS_FLAG).apply { color = hill },
            )
        }
        return b.asImageBitmap()
    }
}
