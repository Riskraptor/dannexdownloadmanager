package ke.co.kavangi.dannex.downloads

import androidx.annotation.StringRes
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.NetState
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.data.Settings

/**
 * What a download waits for, when it can't run now: kept in its row (`error`, as `wait-…`) so
 * the list says it in plain words, and so the right thing wakes it (the network, the charger,
 * its queue's hour, free space).
 */
enum class Hold(val code: String, @get:StringRes val words: Int) {
    NETWORK("wait-network", R.string.status_waiting_network),
    WIFI("wait-wifi", R.string.status_waiting_wifi),
    ROAMING("wait-roaming", R.string.status_waiting_roaming),
    COMPUTER("wait-computer", R.string.status_waiting_computer),

    /** Its queue's hour. */
    SCHEDULE("wait-schedule", R.string.status_waiting_schedule),

    /** Its queue was stopped by the person. */
    STOPPED("wait-queue", R.string.status_waiting_queue),
    CHARGER("wait-charger", R.string.status_waiting_charger),
    SPACE("wait-space", R.string.status_waiting_space),

    /** The Wi-Fi wants signing in first. */
    SIGN_IN("wait-sign-in", R.string.status_waiting_sign_in),

    /** The folder it goes to is out of reach: its memory card is out, or DDM's permission was taken back. */
    FOLDER("wait-folder", R.string.status_waiting_folder),
    ;

    companion object {
        fun of(code: String?) = entries.firstOrNull { it.code == code }
    }
}

/** The phone as the rules see it at one moment. */
data class Conditions(
    val net: NetState,
    val charging: Boolean,
    /** What a download's queue asks for it (null: it is in none). */
    val queue: (DownloadEntity) -> QueueTerms? = { null },
    /** Whether a computer's address can be reached now (its home network, a VPN, from anywhere). */
    val computerReachable: (DownloadEntity) -> Boolean = { false },
    /** Free bytes where a download goes (null: unknown, taken as enough). */
    val free: (DownloadEntity) -> Long? = { null },
    /** The bytes a download's part holds on its disk already, set aside or written (null: unknown). */
    val onDisk: (DownloadEntity) -> Long? = { null },
    /** Whether a download's folder can be written in now. */
    val folder: (DownloadEntity) -> Boolean = { true },
)

/** What a queue asks for its downloads at one moment: whether it rests, and what it has of its own beside Settings. */
data class QueueTerms(
    val hold: Hold? = null,
    /** Wi-Fi only, or any network (null: as Settings says). */
    val wifiOnly: Boolean? = null,
    val charging: Boolean = false,
)

/**
 * Whether a download may run now under its queue and the person's settings, and when not, what it
 * waits for. A computer's file needs only to reach that computer: queues, Wi-Fi only and the
 * charger are for downloads from the internet, paid by the amount.
 */
object Rules {
    fun hold(item: DownloadEntity, s: Settings, c: Conditions): Hold? {
        val n = c.net
        if (item.error == Hold.FOLDER.code && !c.folder(item)) return Hold.FOLDER
        val q = if (item.computerId == null) c.queue(item) else null
        // Its queue first: one that rests until 01:00 waits for that, whatever the network does meanwhile.
        q?.hold?.let { return it }
        // Room before the rest: with another wait written over it, a full phone's download would
        // start at the next network (or charger) only to be stopped by the same full phone.
        space(item, s, c)?.let { return it }
        if (!n.connected) return if (item.computerId != null) Hold.COMPUTER else Hold.NETWORK
        if (item.computerId != null) {
            return if (!c.computerReachable(item)) Hold.COMPUTER else null
        }
        if ((q?.wifiOnly ?: s.wifiOnly) && !n.unmetered) return Hold.WIFI
        if (n.roaming && !s.roaming && !n.unmetered) return Hold.ROAMING
        // Every address answers with the Wi-Fi's own page until the person signed in.
        if (n.portal) return Hold.SIGN_IN
        if (!c.charging && (q?.charging == true || (s.chargingForBig && item.size > s.bigFileMb * MB))) return Hold.CHARGER
        return null
    }

    /** Waiting for space only when it was stopped by a full phone, until there is room again. */
    private fun space(item: DownloadEntity, s: Settings, c: Conditions): Hold? {
        if (item.error != Problem.DISK_FULL.code && item.error != Hold.SPACE.code) return null
        val free = c.free(item) ?: return null
        val need = stillNeeds(item.size, item.done, c.onDisk(item)) + s.minFreeMb * MB
        return if (free < need) Hold.SPACE else null
    }

    /**
     * The bytes the disk must still give a file of [size] to finish: what its part doesn't hold
     * yet. A part set aside whole at the start ([onDisk], its bytes on the disk) needs nothing
     * more, though only [done] of it is written: counting the rest again would call a phone full
     * that has all the room the file needs, at the first resume of a large file.
     */
    fun stillNeeds(size: Long, done: Long, onDisk: Long?): Long =
        if (size <= 0) 0 else (size - maxOf(done, onDisk ?: 0L)).coerceAtLeast(0)

    /** Milliseconds before try [n] (1, 2, …) of a failed download: the person's wait, or 2, 4, 8… up to 60 s. */
    fun retryDelay(s: Settings, n: Int): Long =
        if (s.retryWaitSeconds > 0) s.retryWaitSeconds * 1000L else ke.co.kavangi.dannex.core.Backoff.after(n)

    /**
     * Whether a failure of [problem] is tried again by itself, this being try [n]. A web page
     * instead of the file is the address's fault for good, unless it came over a network behind
     * which Android hasn't found the internet ([net]): then it may be the Wi-Fi's sign-in page.
     */
    fun retries(s: Settings, problem: Problem, n: Int, net: NetState = NetState()): Boolean =
        (problem.retry || (problem == Problem.WEB_PAGE && (net.portal || !net.validated))) && n <= s.retryCount

    /**
     * Which try in a row a failure of [now] is, [before] being the download as that try began:
     * one that brought bytes starts the count again. A day's download over a line that drops now
     * and then isn't given up for the drops it got over; one that can't go on from where it was
     * starts from nothing each time, so its tries all count.
     */
    fun tries(before: DownloadEntity, now: DownloadEntity): Int =
        if (now.resumable && now.done > before.done) 1 else now.retries + 1

    const val MB = 1024L * 1024L
}
