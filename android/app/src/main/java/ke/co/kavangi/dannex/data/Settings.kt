package ke.co.kavangi.dannex.data

enum class ThemeChoice { SYSTEM, LIGHT, DARK }

/** Where a shared link goes without asking. */
object ShareTarget {
    const val ASK = "ask"
    const val PHONE = "phone"
    // Otherwise a paired computer's id (its authority's SHA-256).

    /** What is shared, each kind with its own remembered place. */
    const val KIND_LINK = "link"
    const val KIND_VIDEO = "video"
    const val KIND_TORRENT = "torrent"
    const val KIND_FILES = "files"
}

/** The quality a shared video page is downloaded in, as the desktop names them. */
enum class VideoQuality(val wire: String) {
    ASK(""), BEST("best"), Q1080("1080"), Q720("720"), Q480("480"), MP3("mp3"), AUDIO("audio"), ON_COMPUTER("ask");

    companion object {
        fun of(wire: String?) = entries.firstOrNull { it.wire == wire } ?: ASK
    }
}

/** What happens when a download's name is already taken in its folder. */
enum class Duplicates {
    /** Ask each time: keep both, replace, or skip. */
    ASK,

    /** Keep both: the new one numbered, `name (1).ext`, as the desktop does. */
    RENAME,

    /** The new file takes the old one's place. */
    REPLACE,

    /** The download isn't added. */
    SKIP,
}

/** How strictly torrents talk to others. */
enum class TorrentEncryption { PREFER, REQUIRE, OFF }

/** The subtitles' colour. */
enum class SubtitleColor(val argb: Long) {
    WHITE(0xFFFFFFFF), YELLOW(0xFFFFE14D), CYAN(0xFF7FE7FF), GREEN(0xFF8CF29B)
}

/** The buttons on "Download complete". */
enum class DoneActions { OPEN_SHARE, OPEN, NONE }

/** DDM's accent: its own blue, or one of the comet's other inks (never the phone's wallpaper). */
enum class Accent { BLUE, AMBER, PLUM, GREEN, EMBER }

/** Motion: as the phone's "Remove animations" says, always reduced, or always full. */
enum class Motion { SYSTEM, REDUCED, FULL }

/** The kinds of link the clipboard offers to download. */
object ClipKinds {
    const val FILES = "files"
    const val VIDEOS = "videos"
    const val TORRENTS = "torrents"
    const val PAGES = "pages"
    val ALL = setOf(FILES, VIDEOS, TORRENTS, PAGES)

    /** Offered unless changed: files, video pages and magnets (an article's link isn't). */
    val DEFAULT = setOf(FILES, VIDEOS, TORRENTS)
}

/** What the Downloads page is ordered by: newest first, A to Z, largest first, fastest first. */
enum class ListSort { ADDED, NAME, SIZE, SPEED }

/** Days of the week as bits, Monday first (bit 0) to Sunday (bit 6). */
object Days {
    const val ALL = 0x7F
    const val WEEKDAYS = 0x1F
    const val WEEKEND = 0x60

    /** ISO day of the week (Monday 0 … Sunday 6) of a [java.util.Calendar.DAY_OF_WEEK]. */
    fun iso(calendarDay: Int): Int = (calendarDay + 5) % 7

    fun has(days: Int, iso: Int) = days and (1 shl iso) != 0
}

/**
 * Every setting, with its default. A field added later reads as its default from an older
 * settings file (SettingsStore never removes or renames a key).
 */
data class Settings(
    // ---- Saving --------------------------------------------------------------------------
    /** A folder chosen in Settings (a document tree's address); empty: Download/Dannex. */
    val folderUri: String = "",
    val folderLabel: String = "",
    /**
     * Videos, music, pictures and documents go to the phone's Movies, Music, Pictures and Documents (in Dannex).
     * Off by default: files go to Download/Dannex as in 2.3, so an updated phone saves where it did.
     */
    val sortByKind: Boolean = false,
    /** Folders per kind of file (`video`, `music`, `pictures`, `documents`, `apps`, `other`): address and name. */
    val kindFolders: Map<String, Pair<String, String>> = emptyMap(),
    /** Ask where to save each download added on the phone. */
    val askFolder: Boolean = false,
    /** A name already taken in the folder. */
    val duplicates: Duplicates = Duplicates.RENAME,
    /** Downloads wait while less than this is free where they go (MB). */
    val minFreeMb: Int = 200,
    /** A download that stopped for good keeps what it has (Try again goes on from there). */
    val keepPartials: Boolean = true,

    // ---- Downloads -----------------------------------------------------------------------
    val connections: Int = 4,
    val filesAtOnce: Int = 2,
    /** KB/s; 0: no limit. */
    val speedLimit: Int = 0,
    /** A lower limit on [limitDays] from [limitStart] until [limitEnd] (minutes of the day). */
    val limitScheduleOn: Boolean = false,
    val limitStart: Int = 8 * 60,
    val limitEnd: Int = 18 * 60,
    val limitDays: Int = Days.WEEKDAYS,
    val limitScheduledKbps: Int = 512,
    /**
     * The main queue's hours: from [scheduleStart] until [scheduleEnd] on [scheduleDays]. Before there
     * were queues they were set here and held every download; now the queue has them (`queues/Queues.kt`)
     * and writes them here too, so a settings file carries them to another phone as it always did.
     */
    val scheduleOn: Boolean = false,
    val scheduleStart: Int = 60,
    val scheduleEnd: Int = 7 * 60,
    val scheduleDays: Int = Days.ALL,
    /** The queue downloads added on the phone go to unless another is picked; 0: none, they run as soon as they may. */
    val newQueue: Int = QueueEntity.MAIN.toInt(),
    /** Times a failed download is tried again by itself. */
    val retryCount: Int = 8,
    /** Seconds between tries; 0: growing (2, 4, 8… up to 60 s). */
    val retryWaitSeconds: Int = 0,

    // ---- Network and battery ------------------------------------------------------------
    val wifiOnly: Boolean = true,
    /** Downloads go on while roaming on mobile data (off: they wait). */
    val roaming: Boolean = false,
    /** Files larger than [bigFileMb] wait for the charger. */
    val chargingForBig: Boolean = false,
    val bigFileMb: Int = 1024,
    /** A download stopped by the network goes on when it is back (off: it pauses). */
    val resumeOnNetwork: Boolean = true,
    /** Downloads go on after the phone restarts, without opening the app. */
    val resumeAfterReboot: Boolean = true,

    // ---- Clipboard and sharing ----------------------------------------------------------
    val clipboardCatch: Boolean = true,
    val clipboardKinds: Set<String> = ClipKinds.DEFAULT,
    val shareTarget: String = ShareTarget.ASK,
    /** Where each kind of shared thing goes without asking (`ShareTarget.KIND_*` to a target). */
    val targets: Map<String, String> = emptyMap(),
    val videoQuality: VideoQuality = VideoQuality.ASK,

    // ---- Computers ----------------------------------------------------------------------
    /** Where files the computers send go (a document tree's address); empty: as phone downloads. */
    val receivedUri: String = "",
    val receivedLabel: String = "",
    /** Files a computer sends are saved at once (off: each waits for Save). */
    val autoReceive: Boolean = true,
    /** Files larger than this (MB) wait for Save; 0: none does. */
    val receiveAskMb: Int = 0,
    /**
     * Computers are reached from anywhere (mobile data, another Wi-Fi), straight to them when a
     * path can be made, through the relay otherwise; off: only on the same network as them.
     */
    val reachAnywhere: Boolean = true,

    // ---- Torrents -----------------------------------------------------------------------
    /** Torrents may use mobile data (off: they wait for Wi-Fi, and listen on no port meanwhile). */
    val torrentMobileData: Boolean = false,
    /** KB/s; 0: no limit. */
    val torrentDownloadLimit: Int = 0,
    val torrentUploadLimit: Int = 0,
    /** Keep sharing a torrent after it is complete (off: it stops once complete). */
    val torrentSeed: Boolean = false,
    /** Stop sharing at this ratio (percent of its size uploaded); 0: no limit. */
    val seedRatio: Int = 0,
    /** Stop sharing after this many minutes; 0: no limit. */
    val seedMinutes: Int = 0,
    /** Keep sharing on mobile data (off: only on Wi-Fi). */
    val seedOnMobile: Boolean = false,
    /** The port torrents listen on; 0: one chosen by itself. */
    val torrentPort: Int = 0,
    val torrentEncryption: TorrentEncryption = TorrentEncryption.PREFER,
    val torrentDht: Boolean = true,
    /** Pieces in order, so a video plays sooner while it downloads. */
    val torrentSequential: Boolean = false,
    val torrentUri: String = "",
    val torrentLabel: String = "",
    /** Settings shows whether DDM opens magnet links; asked once at the first start. */
    val askedTorrentDefault: Boolean = false,

    // ---- Player -------------------------------------------------------------------------
    /** A wide video turns the player to landscape once (off: the player turns with the phone only). */
    val wideLandscape: Boolean = false,
    /** Swipes for brightness and volume, double tap to skip. */
    val playerGestures: Boolean = true,
    val seekSeconds: Int = 10,
    val resumePlayback: Boolean = true,
    val autoNextEpisode: Boolean = true,
    /** The subtitles' language chosen first (ISO 639-1); empty: the phone's. */
    val subtitleLanguage: String = "",
    /** Percent of the normal size. */
    val subtitleSize: Int = 100,
    val subtitleColor: SubtitleColor = SubtitleColor.WHITE,
    /** A dark box behind the subtitles (off: an outline). */
    val subtitleBox: Boolean = false,
    /** The sound's language chosen first; empty: the phone's. */
    val audioLanguage: String = "",
    /** Percent: 100 is normal speed. */
    val playbackSpeed: Int = 100,
    val backgroundAudio: Boolean = true,
    val pictureInPicture: Boolean = true,

    // ---- Notifications ------------------------------------------------------------------
    val notifications: Boolean = true,
    val notifyProgress: Boolean = true,
    val notifyDone: Boolean = true,
    val notifyReceived: Boolean = true,
    val notifyFailed: Boolean = true,
    val notifySound: Boolean = true,
    val notifyVibrate: Boolean = true,
    val doneActions: DoneActions = DoneActions.OPEN_SHARE,

    // ---- Appearance ---------------------------------------------------------------------
    val theme: ThemeChoice = ThemeChoice.SYSTEM,
    val accent: Accent = Accent.BLUE,
    /** Rows a little closer together. */
    val compact: Boolean = false,
    val motion: Motion = Motion.SYSTEM,
    /** The Downloads page's order, and whether it is turned round. */
    val listSort: ListSort = ListSort.ADDED,
    val listReversed: Boolean = false,
    /** The app's own language (a BCP 47 tag); empty: the phone's. */
    val language: String = "",

    // ---- Privacy and data ---------------------------------------------------------------
    /** Finished downloads leave the list after this many days (files stay); 0: never. */
    val historyDays: Int = 0,

    // ---- About --------------------------------------------------------------------------
    /** Look for a new version of the app on DDM's releases page, once a day. */
    val checkUpdates: Boolean = true,

    // ---- Asked once ---------------------------------------------------------------------
    /** Battery optimisation was asked about once (with its reason). */
    val askedBattery: Boolean = false,
    /** Notifications and the Download folder were asked for, at the first download on the phone. */
    val askedPhone: Boolean = false,
    /** The first start's welcome was answered (pair, or skip for now). */
    val welcomeDone: Boolean = false,
    /** The Phone tab's card to finish setting up (pairing) was hidden. */
    val setupHidden: Boolean = false,
) {
    /** Where a shared [kind] goes: its remembered place, else ask. */
    fun targetFor(kind: String): String = targets[kind] ?: if (kind == ShareTarget.KIND_LINK) shareTarget else ShareTarget.ASK

    /**
     * Settings → Privacy and data → Reset: every setting as DDM comes, but what belongs to this
     * phone stays (the folders picked and their permissions, what was asked once, the language
     * Android shows for the app).
     */
    fun reset(): Settings = Settings(
        folderUri = folderUri, folderLabel = folderLabel, kindFolders = kindFolders,
        receivedUri = receivedUri, receivedLabel = receivedLabel, torrentUri = torrentUri, torrentLabel = torrentLabel,
        askedTorrentDefault = askedTorrentDefault, askedBattery = askedBattery, askedPhone = askedPhone,
        welcomeDone = welcomeDone, setupHidden = setupHidden, language = language,
    )

    /** Whether notifications of [kind] are shown (the master switch and the kind's own). */
    fun notifies(kind: NoticeKind): Boolean = notifications && when (kind) {
        NoticeKind.PROGRESS -> notifyProgress
        NoticeKind.DONE -> notifyDone
        NoticeKind.RECEIVED -> notifyReceived
        NoticeKind.FAILED -> notifyFailed
    }

    companion object {
        const val MAX_CONNECTIONS = 16
        const val MAX_FILES_AT_ONCE = 6
        const val MAX_RETRIES = 20

        /** Kinds of file that can have a folder of their own. */
        val FOLDER_KINDS = listOf("video", "music", "pictures", "documents", "apps", "other")
    }
}

/** The kinds of notification a person can turn off one by one. */
enum class NoticeKind { PROGRESS, DONE, RECEIVED, FAILED }
