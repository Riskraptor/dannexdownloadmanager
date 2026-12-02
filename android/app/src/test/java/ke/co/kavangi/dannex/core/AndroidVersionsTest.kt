package ke.co.kavangi.dannex.core

import android.Manifest
import android.app.Application
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.test.core.app.ApplicationProvider
import ke.co.kavangi.dannex.data.Db
import ke.co.kavangi.dannex.data.UploadEntity
import ke.co.kavangi.dannex.downloads.Notices
import ke.co.kavangi.dannex.downloads.Storage
import ke.co.kavangi.dannex.ui.settings.TorrentDefault
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/**
 * The parts that differ from one Android to the next, on each of them (Android 7 to 16: Robolectric
 * has no Android 6, which lint's NewApi check covers):
 * every call newer than Android 6 is guarded, and the older way still works.
 * A plain Application stands in for DdmApp (whose start loads libtorrent's native library).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [24, 26, 28, 29, 31, 33, 34, 35, 36], application = Application::class)
class AndroidVersionsTest {
    private val app: Application = ApplicationProvider.getApplicationContext()

    @Test
    fun the_network_is_followed() {
        val n = NetworkMonitor(app)
        // Robolectric's phone starts connected; whichever it says, reading again doesn't throw.
        assertEquals(n.state.value.connected, n.refresh().connected)
    }

    @Test
    fun notifications_are_made_and_shown() {
        shadowOf(app).grantPermissions(Manifest.permission.POST_NOTIFICATIONS)
        val notices = Notices(app).apply { createChannels() }
        val active = notices.active(files = 2, torrents = 0, speed = 1000, done = 10, size = 100)
        assertEquals(1, active.actions?.size ?: 0)
        notices.done(7, "Sintel.mp4", from = null, uri = Uri.parse("content://x/1"))
        notices.failed(8, "big.iso", "The server refused")
        notices.uploaded(9, "a.jpg", "TEST-PC", "C:\\Users\\t\\Downloads\\a.jpg")
        val shown = shadowOf(app.getSystemService(android.app.NotificationManager::class.java)).allNotifications
        assertEquals(3, shown.size)
        if (Build.VERSION.SDK_INT >= 26) {
            assertEquals(4, app.getSystemService(android.app.NotificationManager::class.java).notificationChannels.size)
        }
    }

    @Test
    fun the_default_folder_is_download_dannex_or_the_apps_own() {
        val dir = Storage(app).defaultDir()
        assertEquals("Dannex", dir.name)
    }

    @Test
    fun the_settings_pages_open_with_what_each_android_has() {
        SystemPages.notifications(app)
        val notif = shadowOf(app).nextStartedActivity
        assertEquals(
            if (Build.VERSION.SDK_INT >= 26) Settings.ACTION_APP_NOTIFICATION_SETTINGS else Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            notif.action,
        )
        SystemPages.installApps(app)
        assertEquals(
            if (Build.VERSION.SDK_INT >= 26) Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES else Settings.ACTION_SECURITY_SETTINGS,
            shadowOf(app).nextStartedActivity.action,
        )
        SystemPages.wifi(app)
        assertEquals(
            if (Build.VERSION.SDK_INT >= 29) Settings.Panel.ACTION_WIFI else Settings.ACTION_WIFI_SETTINGS,
            shadowOf(app).nextStartedActivity.action,
        )
        TorrentDefault.openSettings(app)
        assertEquals(
            if (Build.VERSION.SDK_INT >= 31) Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS else Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            shadowOf(app).nextStartedActivity.action,
        )
        assertTrue(shadowOf(app).nextStartedActivity == null)
    }

    @Test
    fun magnet_links_open_in_ddm_when_it_is_the_only_app_for_them() {
        assertEquals(TorrentDefault.Who.Ddm, TorrentDefault.who(app))
    }

    @Test
    fun the_widget_without_widgets_does_nothing() {
        ActiveWidget.update(app, running = 1, speed = 2048)
    }

    @Test
    fun the_database_keeps_an_upload() = runBlocking {
        val db = Db.inMemory(app)
        val id = db.uploads().insert(UploadEntity(computerId = "ca", uri = "content://x/2", name = "a.jpg", size = 3, mime = "image/jpeg"))
        db.uploads().upsert(db.uploads().get(id)!!.copy(savedIn = "C:\\x"))
        assertEquals("C:\\x", db.uploads().get(id)?.savedIn)
        db.close()
    }

    @Test
    fun the_formats_read_in_latin_digits() {
        val f = Formats(app)
        assertNotNull(f.size(1_500_000))
        assertTrue(f.size(1_500_000).any { it in '0'..'9' })
    }

    @Test
    fun a_shared_link_opens_the_share_screen() {
        val i = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, "https://webtorrent.io/torrents/sintel.torrent")
            .setPackage(app.packageName)
        val found = app.packageManager.queryIntentActivities(i, 0)
        assertTrue(found.any { it.activityInfo.name.endsWith("ShareActivity") })
    }
}
