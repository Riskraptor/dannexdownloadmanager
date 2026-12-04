package ke.co.kavangi.dannex.ui.shots

import ke.co.kavangi.dannex.data.ComputerEntity
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.DownloadInfo
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.remote.ListAnswer
import ke.co.kavangi.dannex.remote.Status
import ke.co.kavangi.dannex.remote.Via
import ke.co.kavangi.dannex.torrent.TorrentFile
import ke.co.kavangi.dannex.torrent.TorrentPhase
import ke.co.kavangi.dannex.torrent.TorrentView
import ke.co.kavangi.dannex.ui.phone.Entry

/** Made-up downloads, computers and sends for the screens' pictures (public test files' names). */
object FakeData {
    private const val MB = 1L shl 20
    val now = 1_764_840_000_000L

    private fun d(id: Long, name: String, state: DownloadState, size: Long, done: Long, error: String? = null, from: String? = null, ago: Long = 0) =
        DownloadEntity(
            id = id, url = "https://example.org/$name", fileName = name, dir = "/storage/emulated/0/Download",
            size = size, done = done, state = state, error = error, addedAt = now - ago, computerId = from,
        )

    val pc = ComputerEntity(
        caSha256 = "a1", name = "Studio PC", host = "192.168.1.20", port = 8463, caDer = ByteArray(0),
        deviceId = "p1", tokenCipher = "", tokenIv = "", pairedAt = now - 86_400_000L * 9, lastSeen = now,
    )
    val laptop = ComputerEntity(
        caSha256 = "b2", name = "Office laptop", host = "192.168.1.31", port = 8463, caDer = ByteArray(0),
        deviceId = "p2", tokenCipher = "", tokenIv = "", pairedAt = now - 86_400_000L * 30, lastSeen = now - 3_600_000L * 5,
    )
    val newPc = ComputerEntity(
        caSha256 = "c3", name = "Living room", host = "192.168.1.40", port = 8463, caDer = ByteArray(0),
        deviceId = "p3", tokenCipher = "", tokenIv = "", pairedAt = now - 60_000L, lastSeen = now - 60_000L,
    )

    val downloads: List<Entry> = listOf(
        Entry.Download(d(1, "Big_Buck_Bunny_1080p.mp4", DownloadState.RUNNING, 691 * MB, 428 * MB), Live(428 * MB, 691 * MB, (3.4 * MB).toLong(), 8)),
        Entry.Torrent(
            TorrentView(
                hash = "08ada5a7a6183aae1e09d831df6748d566095a10", name = "Sintel (2010) 4K", phase = TorrentPhase.DOWNLOADING,
                size = 1_800 * MB, done = 520 * MB, downSpeed = (1.9 * MB).toLong(), upSpeed = 120_000, seeds = 41, peers = 63,
                files = listOf(TorrentFile(0, "Sintel/sintel-4k.mkv", 1_800 * MB, 520 * MB)), dir = "", addedAt = now - 60_000,
            ),
        ),
        Entry.Download(d(3, "ubuntu-24.04-desktop-amd64.iso", DownloadState.QUEUED, 5_900 * MB, 0, ago = 120_000), null),
        Entry.Download(d(4, "Annual report 2025.pdf", DownloadState.PAUSED, 18 * MB, 7 * MB, ago = 300_000), null),
        Entry.Download(d(5, "fdroid-1.21.apk", DownloadState.ERROR, 12 * MB, 3 * MB, error = "HTTP 403", ago = 600_000), null),
        Entry.Download(d(6, "Kenyan jazz session.mp3", DownloadState.DONE, 9 * MB, 9 * MB, from = "a1", ago = 3_600_000), null),
        Entry.Download(d(7, "holiday-photos.zip", DownloadState.DONE, 240 * MB, 240 * MB, ago = 90_000_000), null),
    )

    private fun list(running: Boolean) = ListAnswer(
        downloads = listOf(
            DownloadInfo(11, "Elephants_Dream_1080p.mkv", status = if (running) Status.DOWNLOADING else Status.COMPLETE, size = 815 * MB, downloaded = 512 * MB, speed = 6 * MB),
            DownloadInfo(12, "LibreOffice_25.8_Win_x86-64.msi", status = Status.DOWNLOADING, size = 352 * MB, downloaded = 90 * MB, speed = 2 * MB),
            DownloadInfo(13, "Tears_of_Steel_4k.mov", status = Status.COMPLETE, size = 6_200 * MB, downloaded = 6_200 * MB),
            DownloadInfo(14, "podcast-episode-212.mp3", status = Status.STOPPED, size = 64 * MB, downloaded = 20 * MB),
        ),
        speed = 8 * MB,
        free = 212_000L * MB,
    )

    val computers = listOf(
        ComputerState(pc, link = Link.CONNECTED, via = Via.HOME, list = list(true), updatedAt = now),
        ComputerState(laptop, link = Link.OFFLINE, failure = Failure.UNREACHABLE, list = list(false), waiting = 2),
        ComputerState(newPc, link = Link.OFFLINE, failure = Failure.UNREACHABLE, noLocalNetwork = true),
    )

    val uploads: List<UploadEntity> = listOf(
        UploadEntity(id = 1, computerId = "a1", uri = "", name = "IMG_20261204_101533.jpg", size = 4 * MB, mime = "image/jpeg", sent = (2.6 * MB).toLong(), state = DownloadState.RUNNING),
        UploadEntity(id = 2, computerId = "b2", uri = "", name = "Wedding video.mp4", size = 1_200 * MB, mime = "video/mp4", state = DownloadState.QUEUED),
        UploadEntity(id = 3, computerId = "a1", uri = "", name = "Invoice-0042.pdf", size = 2 * MB, mime = "application/pdf", sent = 2 * MB, state = DownloadState.DONE, savedIn = "C:\\Users\\me\\Downloads\\Invoice-0042.pdf"),
        UploadEntity(id = 4, computerId = "a1", uri = "", name = "Drone footage 4K.mp4", size = 9_000 * MB, mime = "video/mp4", sent = 300 * MB, state = DownloadState.ERROR, error = "NO_SPACE:9437184000:2147483648"),
    )
}
