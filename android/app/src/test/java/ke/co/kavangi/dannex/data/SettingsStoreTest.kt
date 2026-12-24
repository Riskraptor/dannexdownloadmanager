package ke.co.kavangi.dannex.data

import android.app.Application
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.mutablePreferencesOf
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.test.core.app.ApplicationProvider
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * The settings file: what is written reads back the same, values out of range come back within
 * it, a file written by Dannex 2.3 (fewer keys) reads as it was with the new settings at their
 * defaults, and Reset keeps what belongs to this phone.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], application = Application::class)
class SettingsStoreTest {
    /** Every field away from its default. */
    private val changed = Settings(
        folderUri = "content://tree/primary%3ADDM", folderLabel = "DDM", sortByKind = true,
        kindFolders = mapOf("video" to ("content://tree/v" to "Films"), "music" to ("content://tree/m" to "Songs")),
        askFolder = true, duplicates = Duplicates.ASK, minFreeMb = 1000, keepPartials = false,
        connections = 12, filesAtOnce = 5, speedLimit = 2048,
        limitScheduleOn = true, limitStart = 9 * 60, limitEnd = 17 * 60 + 30, limitDays = Days.WEEKEND, limitScheduledKbps = 256,
        scheduleOn = true, scheduleStart = 23 * 60, scheduleEnd = 6 * 60, scheduleDays = Days.WEEKDAYS, newQueue = 3,
        retryCount = 3, retryWaitSeconds = 30,
        wifiOnly = false, roaming = true, chargingForBig = true, bigFileMb = 4096, resumeOnNetwork = false, resumeAfterReboot = false,
        clipboardCatch = false, clipboardKinds = setOf(ClipKinds.PAGES, ClipKinds.FILES), shareTarget = ShareTarget.PHONE,
        targets = mapOf(ShareTarget.KIND_VIDEO to "abc123", ShareTarget.KIND_LINK to ShareTarget.PHONE), videoQuality = VideoQuality.Q720,
        receivedUri = "content://tree/r", receivedLabel = "From PC", autoReceive = false, receiveAskMb = 500, reachAnywhere = false,
        torrentMobileData = true, torrentDownloadLimit = 1024, torrentUploadLimit = 64, torrentSeed = true, seedRatio = 150,
        seedMinutes = 120, seedOnMobile = true, torrentPort = 51413, torrentEncryption = TorrentEncryption.REQUIRE, torrentDht = false,
        torrentSequential = true, torrentUri = "content://tree/t", torrentLabel = "Torrents", askedTorrentDefault = true,
        wideLandscape = true, playerGestures = false, seekSeconds = 30, resumePlayback = false, autoNextEpisode = false,
        subtitleLanguage = "sw", subtitleSize = 150, subtitleColor = SubtitleColor.YELLOW, subtitleBox = true, audioLanguage = "fr",
        playbackSpeed = 125, backgroundAudio = false, pictureInPicture = false,
        notifications = false, notifyProgress = false, notifyDone = false, notifyReceived = false, notifyFailed = false,
        notifySound = false, notifyVibrate = false, doneActions = DoneActions.NONE,
        theme = ThemeChoice.DARK, accent = Accent.PLUM, compact = true, motion = Motion.REDUCED, listSort = ListSort.SIZE, listReversed = true, language = "de",
        historyDays = 30, checkUpdates = false, askedBattery = true, askedPhone = true, welcomeDone = true, setupHidden = true,
    )

    private fun roundTrip(s: Settings): Settings {
        val p = mutablePreferencesOf()
        SettingsStore.write(p, s)
        return SettingsStore.read(p)
    }

    @Test
    fun every_setting_reads_back_as_written() {
        assertEquals(changed, roundTrip(changed))
        assertEquals(Settings(), roundTrip(Settings()))
        // The test's settings really differ from the defaults in every field.
        val fields = Settings::class.java.declaredFields.filter { !java.lang.reflect.Modifier.isStatic(it.modifiers) }
        fields.forEach { f ->
            f.isAccessible = true
            assertTrue("${f.name} is at its default in the test", f.get(changed) != f.get(Settings()))
        }
    }

    @Test
    fun nothing_written_reads_as_the_defaults() {
        assertEquals(Settings(), SettingsStore.read(mutablePreferencesOf()))
    }

    @Test
    fun values_out_of_range_come_back_within_it() {
        val p = mutablePreferencesOf(
            intPreferencesKey("connections") to 99,
            intPreferencesKey("files_at_once") to 0,
            intPreferencesKey("speed_limit") to -5,
            intPreferencesKey("schedule_start") to 5000,
            intPreferencesKey("schedule_days") to 0xFFF,
            intPreferencesKey("retry_count") to 500,
            intPreferencesKey("seek_seconds") to 1,
            intPreferencesKey("subtitle_size") to 9000,
            intPreferencesKey("torrent_port") to 80,
            stringPreferencesKey("theme") to "PURPLE",
            stringPreferencesKey("video_quality") to "8k",
            stringPreferencesKey("clipboard_kinds") to "files,nonsense,videos",
        )
        val s = SettingsStore.read(p)
        assertEquals(Settings.MAX_CONNECTIONS, s.connections)
        assertEquals(1, s.filesAtOnce)
        assertEquals(0, s.speedLimit)
        assertEquals(24 * 60 - 1, s.scheduleStart)
        assertEquals(Days.ALL, s.scheduleDays)
        assertEquals(Settings.MAX_RETRIES, s.retryCount)
        assertEquals(5, s.seekSeconds)
        assertEquals(300, s.subtitleSize)
        // Ports below 1024 need rights an app hasn't: one chosen by itself instead.
        assertEquals(0, s.torrentPort)
        assertEquals(ThemeChoice.SYSTEM, s.theme)
        assertEquals(VideoQuality.ASK, s.videoQuality)
        assertEquals(setOf(ClipKinds.FILES, ClipKinds.VIDEOS), s.clipboardKinds)
        // And what is written is what was read.
        val again = mutablePreferencesOf().apply { SettingsStore.write(this, Settings(connections = 99)) }
        assertEquals(Settings.MAX_CONNECTIONS, again[intPreferencesKey("connections")])
    }

    @Test
    fun a_file_from_dannex_2_3_reads_as_it_was() {
        // The keys and encodings 2.3 wrote, as an updated phone has them.
        val old = mutablePreferencesOf(
            stringPreferencesKey("folder_uri") to "content://tree/primary%3AMovies",
            stringPreferencesKey("folder_label") to "Movies",
            intPreferencesKey("connections") to 8,
            intPreferencesKey("files_at_once") to 3,
            booleanPreferencesKey("wifi_only") to false,
            intPreferencesKey("speed_limit") to 1024,
            booleanPreferencesKey("notifications") to false,
            stringPreferencesKey("theme") to "DARK",
            stringPreferencesKey("share_target") to "phone",
            stringPreferencesKey("video_quality") to "1080",
            stringPreferencesKey("subtitle_language") to "sw",
            booleanPreferencesKey("background_audio") to false,
            booleanPreferencesKey("pip") to false,
            booleanPreferencesKey("resume_playback") to false,
            booleanPreferencesKey("auto_next") to false,
            booleanPreferencesKey("wide_landscape") to true,
            booleanPreferencesKey("torrent_mobile_data") to true,
            intPreferencesKey("torrent_upload_limit") to 100,
            booleanPreferencesKey("torrent_seed") to true,
            booleanPreferencesKey("asked_torrent_default") to true,
            stringPreferencesKey("share_targets") to "video=abc;torrent=phone",
            booleanPreferencesKey("asked_battery") to true,
            booleanPreferencesKey("asked_phone") to true,
            booleanPreferencesKey("check_updates") to false,
            stringPreferencesKey("received_uri") to "content://tree/r",
            stringPreferencesKey("received_label") to "Sent",
            stringPreferencesKey("kind_folders") to "video\tcontent://tree/v\tFilms\nmusic\tcontent://tree/m\tSongs",
            booleanPreferencesKey("ask_folder") to true,
            booleanPreferencesKey("schedule_on") to true,
            intPreferencesKey("schedule_start") to 120,
            intPreferencesKey("schedule_end") to 360,
            booleanPreferencesKey("welcome_done") to true,
            booleanPreferencesKey("setup_hidden") to true,
        )
        val s = SettingsStore.read(old)
        val expected = Settings(
            folderUri = "content://tree/primary%3AMovies", folderLabel = "Movies", connections = 8, filesAtOnce = 3,
            wifiOnly = false, speedLimit = 1024, notifications = false, theme = ThemeChoice.DARK, shareTarget = ShareTarget.PHONE,
            videoQuality = VideoQuality.Q1080, subtitleLanguage = "sw", backgroundAudio = false, pictureInPicture = false,
            resumePlayback = false, autoNextEpisode = false, wideLandscape = true, torrentMobileData = true, torrentUploadLimit = 100,
            torrentSeed = true, askedTorrentDefault = true, targets = mapOf("video" to "abc", "torrent" to "phone"),
            askedBattery = true, askedPhone = true, checkUpdates = false, receivedUri = "content://tree/r", receivedLabel = "Sent",
            kindFolders = mapOf("video" to ("content://tree/v" to "Films"), "music" to ("content://tree/m" to "Songs")),
            askFolder = true, scheduleOn = true, scheduleStart = 120, scheduleEnd = 360, welcomeDone = true, setupHidden = true,
        )
        assertEquals(expected, s)
        // A schedule from 2.3 had no days: it holds every day, as it did.
        assertEquals(Days.ALL, s.scheduleDays)
        // Files keep going where 2.3 put them: not sorted into the phone's folders by kind.
        assertEquals(false, s.sortByKind)
        assertEquals(false, SettingsStore.read(mutablePreferencesOf(booleanPreferencesKey("wifi_only") to true)).sortByKind)
        // Written back by 2.4, 2.3's keys keep their values and encodings.
        val p = mutablePreferencesOf().apply { SettingsStore.write(this, s) }
        old.asMap().forEach { (k, v) -> assertEquals("key ${k.name}", v, p.asMap()[k]) }
    }

    @Test
    fun a_file_from_dannex_2_4_5_reads_as_it_was() {
        val now = mutablePreferencesOf().apply { SettingsStore.write(this, changed) }.asMap().mapKeys { it.key.name }
        // Every key 2.4.5 wrote is still written, with its type: one of another type would throw when read.
        for ((name, type) in KEYS_2_4_5) assertEquals("key $name", type, now[name]?.let(::typeOf))
        // What 2.4.5 left on the phone: only its keys (their encodings haven't changed since).
        val old = mutablePreferencesOf()
        for ((name, v) in now) {
            if (name !in KEYS_2_4_5) continue
            when (v) {
                is Boolean -> old[booleanPreferencesKey(name)] = v
                is Int -> old[intPreferencesKey(name)] = v
                is String -> old[stringPreferencesKey(name)] = v
                else -> error("$name: ${v::class}")
            }
        }
        val d = Settings()
        assertEquals(changed.copy(newQueue = d.newQueue, listSort = d.listSort, listReversed = d.listReversed), SettingsStore.read(old))
        // Written back, 2.4.5's keys keep their values, so the phone can go back to it.
        val p = mutablePreferencesOf().apply { SettingsStore.write(this, SettingsStore.read(old)) }
        old.asMap().forEach { (k, v) -> assertEquals("key ${k.name}", v, p.asMap()[k]) }
    }

    private fun typeOf(v: Any): String = when (v) {
        is Boolean -> "boolean"
        is Int -> "int"
        is Long -> "long"
        is String -> "string"
        else -> v::class.java.simpleName
    }

    private companion object {
        /** The keys Dannex 2.4.5's settings held, with their types, as its SettingsStore (tag v2.4.5) wrote them. */
        val KEYS_2_4_5 = mapOf(
            "accent" to "string", "ask_folder" to "boolean", "asked_battery" to "boolean", "asked_phone" to "boolean",
            "asked_torrent_default" to "boolean", "audio_language" to "string", "auto_next" to "boolean", "auto_receive" to "boolean",
            "background_audio" to "boolean", "big_file_mb" to "int", "charging_for_big" to "boolean", "check_updates" to "boolean",
            "clipboard_catch" to "boolean", "clipboard_kinds" to "string", "compact" to "boolean", "connections" to "int",
            "done_actions" to "string", "duplicates" to "string", "files_at_once" to "int", "folder_label" to "string",
            "folder_uri" to "string", "history_days" to "int", "keep_partials" to "boolean", "kind_folders" to "string",
            "language" to "string", "limit_days" to "int", "limit_end" to "int", "limit_schedule_on" to "boolean",
            "limit_scheduled_kbps" to "int", "limit_start" to "int", "min_free_mb" to "int", "motion" to "string",
            "notifications" to "boolean", "notify_done" to "boolean", "notify_failed" to "boolean", "notify_progress" to "boolean",
            "notify_received" to "boolean", "notify_sound" to "boolean", "notify_vibrate" to "boolean", "pip" to "boolean",
            "playback_speed" to "int", "player_gestures" to "boolean", "reach_anywhere" to "boolean", "receive_ask_mb" to "int",
            "received_label" to "string", "received_uri" to "string", "resume_after_reboot" to "boolean", "resume_on_network" to "boolean",
            "resume_playback" to "boolean", "retry_count" to "int", "retry_wait_s" to "int", "roaming" to "boolean",
            "schedule_days" to "int", "schedule_end" to "int", "schedule_on" to "boolean", "schedule_start" to "int",
            "seed_minutes" to "int", "seed_on_mobile" to "boolean", "seed_ratio" to "int", "seek_seconds" to "int",
            "setup_hidden" to "boolean", "share_target" to "string", "share_targets" to "string", "sort_by_kind" to "boolean",
            "speed_limit" to "int", "subtitle_box" to "boolean", "subtitle_color" to "string", "subtitle_language" to "string",
            "subtitle_size" to "int", "theme" to "string", "torrent_dht" to "boolean", "torrent_download_limit" to "int",
            "torrent_encryption" to "string", "torrent_label" to "string", "torrent_mobile_data" to "boolean", "torrent_port" to "int",
            "torrent_seed" to "boolean", "torrent_sequential" to "boolean", "torrent_upload_limit" to "int", "torrent_uri" to "string",
            "video_quality" to "string", "welcome_done" to "boolean", "wide_landscape" to "boolean", "wifi_only" to "boolean",
        )
    }

    @Test
    fun reset_keeps_what_belongs_to_this_phone() {
        val r = changed.reset()
        // Folders, their names, what was asked once and the app's language stay.
        assertEquals(changed.folderUri, r.folderUri)
        assertEquals(changed.kindFolders, r.kindFolders)
        assertEquals(changed.receivedUri, r.receivedUri)
        assertEquals(changed.torrentUri, r.torrentUri)
        assertEquals(changed.torrentLabel, r.torrentLabel)
        assertTrue(r.askedBattery && r.askedPhone && r.welcomeDone && r.setupHidden && r.askedTorrentDefault)
        assertEquals("de", r.language)
        // Everything else is as DDM comes.
        val kept = setOf(
            "folderUri", "folderLabel", "kindFolders", "receivedUri", "receivedLabel", "torrentUri", "torrentLabel",
            "askedTorrentDefault", "askedBattery", "askedPhone", "welcomeDone", "setupHidden", "language",
        )
        Settings::class.java.declaredFields.filter { !java.lang.reflect.Modifier.isStatic(it.modifiers) && it.name !in kept }.forEach { f ->
            f.isAccessible = true
            assertEquals("${f.name} after Reset", f.get(Settings()), f.get(r))
        }
    }

    @Test
    fun notification_kinds_follow_the_main_switch() {
        val s = Settings(notifyDone = false)
        assertTrue(s.notifies(NoticeKind.PROGRESS))
        assertFalse(s.notifies(NoticeKind.DONE))
        NoticeKind.entries.forEach { assertFalse(s.copy(notifications = false).notifies(it)) }
    }

    @Test
    fun each_kind_shared_has_its_own_place() {
        val s = Settings(shareTarget = ShareTarget.PHONE, targets = mapOf(ShareTarget.KIND_VIDEO to "pc"))
        assertEquals("pc", s.targetFor(ShareTarget.KIND_VIDEO))
        // A link without its own place: the older single choice.
        assertEquals(ShareTarget.PHONE, s.targetFor(ShareTarget.KIND_LINK))
        assertEquals(ShareTarget.ASK, s.targetFor(ShareTarget.KIND_TORRENT))
    }

    @Test
    fun the_store_on_the_phone_keeps_changes() = runBlocking {
        val app: Application = ApplicationProvider.getApplicationContext()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        try {
            val store = SettingsStore(app, scope)
            store.update { it.copy(connections = 7, accent = Accent.GREEN) }
            store.setKindFolder("video", "content://tree/v", "Films")
            store.setTargetFor(ShareTarget.KIND_LINK, ShareTarget.PHONE)
            val now = store.current()
            assertEquals(7, now.connections)
            assertEquals(Accent.GREEN, now.accent)
            assertEquals("Films", now.kindFolders["video"]?.second)
            // A link's place is the older single choice too.
            assertEquals(ShareTarget.PHONE, now.shareTarget)
            withTimeout(5_000) { store.flow.first { it.connections == 7 } }
            store.setKindFolder("video", "", "")
            assertTrue(store.current().kindFolders.isEmpty())
            store.replace(now.reset())
            assertEquals(Settings().connections, store.current().connections)
            assertEquals(now.kindFolders, store.current().kindFolders)
        } finally {
            scope.cancel()
        }
    }

    @Test
    fun what_waits_for_the_settings_gets_the_files_own() = runBlocking {
        val app: Application = ApplicationProvider.getApplicationContext()
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
        try {
            SettingsStore(app, scope).update { it.copy(resumeAfterReboot = false, wifiOnly = true) }
            val started = SettingsStore(app, scope)
            withTimeout(5_000) { started.loaded() }
            assertFalse(started.flow.value.resumeAfterReboot)
            // And with nothing but the defaults in the file, it doesn't wait for a change that never comes.
            started.replace(Settings())
            withTimeout(5_000) { SettingsStore(app, scope).loaded() }
        } finally {
            scope.cancel()
        }
    }
}
