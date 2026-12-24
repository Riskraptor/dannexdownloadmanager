package ke.co.kavangi.dannex.share

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.MainActivity
import ke.co.kavangi.dannex.core.readAtMost
import ke.co.kavangi.dannex.graph
import ke.co.kavangi.dannex.naming.Links
import ke.co.kavangi.dannex.remote.PairingLink
import ke.co.kavangi.dannex.remote.RemoteClient
import ke.co.kavangi.dannex.ui.share.ShareScreen
import ke.co.kavangi.dannex.ui.theme.DdmTheme

/**
 * What another app shares with DDM (a link from TikTok, YouTube, Chrome; a magnet link; a
 * .torrent file): a small sheet of DDM's own over that app, which closes back to it. Download
 * on the phone or on a paired computer; one tap by default once the choice is remembered.
 */
class ShareActivity : ComponentActivity() {

    /** Below Android 13: its screens in the language chosen in Settings → Appearance. */
    override fun attachBaseContext(newBase: android.content.Context) {
        super.attachBaseContext(ke.co.kavangi.dannex.core.AppLanguage.wrap(newBase))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val payload = payloadOf(intent)
        // A pairing link (DDM's QR code, shared or opened): the app's pairing screen. Never from a
        // link a browser opened (any web page may open one).
        val pair = if (payload?.fromBrowser == true) null
        else listOfNotNull(payload?.url, payload?.text, intent.dataString).firstNotNullOfOrNull(PairingLink::parse)
        if (pair != null) {
            startActivity(
                Intent(this, MainActivity::class.java).setAction(MainActivity.ACTION_PAIR)
                    .putExtra(MainActivity.EXTRA_LINK, listOfNotNull(payload?.url, payload?.text, intent.dataString).first { PairingLink.parse(it) != null })
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            finish()
            return
        }
        setContent {
            val settings by graph.settings.flow.collectAsStateWithLifecycle()
            DdmTheme(settings.theme, settings.accent, settings.motion, settings.compact) {
                ShareScreen(payload = payload, onClose = { finish() }, openApp = ::openApp, openPage = ::openPage)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        // A second share while this one shows: shown instead.
        setIntent(intent)
        recreate()
    }

    private fun openApp(torrent: String?, download: Long?) {
        startActivity(
            Intent(this, MainActivity::class.java).setAction(MainActivity.ACTION_SHOW)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
                .apply {
                    torrent?.let { putExtra(MainActivity.EXTRA_TORRENT, it) }
                    download?.let { putExtra(MainActivity.EXTRA_DOWNLOAD, it) }
                },
        )
        finish()
    }

    /** The page shared, in Dannex's own browser. */
    private fun openPage(url: String) {
        startActivity(
            Intent(this, MainActivity::class.java).setAction(MainActivity.ACTION_BROWSE).putExtra(MainActivity.EXTRA_LINK, url)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
        )
        finish()
    }

    override fun finish() {
        super.finish()
        // Back to the app that shared, without a slide of DDM's own.
        if (Build.VERSION.SDK_INT >= 34) overrideActivityTransition(OVERRIDE_TRANSITION_CLOSE, 0, android.R.anim.fade_out)
        else @Suppress("DEPRECATION") overridePendingTransition(0, android.R.anim.fade_out)
    }

    private fun payloadOf(intent: Intent?): Payload? {
        intent ?: return null
        return when (intent.action) {
            Intent.ACTION_SEND -> {
                val stream = streamOf(intent)
                val torrent = stream?.takeIf { isTorrent(intent, it) }?.let(::torrentBytes)
                Payload(
                    title = intent.getStringExtra(Intent.EXTRA_SUBJECT) ?: intent.getStringExtra(Intent.EXTRA_TITLE),
                    text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString(),
                    torrent = torrent,
                    torrentName = stream?.lastPathSegment?.substringAfterLast('/'),
                    files = if (torrent == null && stream != null) listOf(stream) else emptyList(),
                )
            }
            Intent.ACTION_SEND_MULTIPLE -> Payload(files = streamsOf(intent))
            Intent.ACTION_VIEW -> {
                val data = intent.data ?: return null
                // A download Dannex's extension caught in Firefox (else nothing: never a torrent).
                if (data.scheme.equals(BrowserLink.SCHEME, true)) return BrowserLink.parse(data.toString())
                // A file another browser hands over instead of downloading it itself: asked like any
                // link a browser opened (its address is all such a browser tells).
                if (Links.isHttp(data.toString())) return Payload(url = data.toString(), fromBrowser = true)
                if (data.scheme.equals("magnet", true)) {
                    Payload(title = Links.magnetName(data.toString()), url = data.toString())
                } else {
                    Payload(torrent = torrentBytes(data), torrentName = data.lastPathSegment?.substringAfterLast('/'))
                }
            }
            else -> null
        }
    }

    private fun isTorrent(intent: Intent, uri: Uri): Boolean =
        intent.type == "application/x-bittorrent" || uri.lastPathSegment?.endsWith(".torrent", true) == true

    private fun streamsOf(intent: Intent): List<Uri> =
        (
            if (Build.VERSION.SDK_INT >= 33) intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
            else @Suppress("DEPRECATION") intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
            ).orEmpty().filterNotNull()

    private fun streamOf(intent: Intent): Uri? =
        if (Build.VERSION.SDK_INT >= 33) intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
        else @Suppress("DEPRECATION") intent.getParcelableExtra(Intent.EXTRA_STREAM)

    /** A .torrent's bytes (at most 10 MB; a torrent file is a bencoded dictionary: `d…`). */
    private fun torrentBytes(uri: Uri): ByteArray? = runCatching {
        contentResolver.openInputStream(uri)?.use { it.readAtMost(RemoteClient.MAX_TORRENT) }
    }.getOrNull()?.takeIf { it.isNotEmpty() && it.size <= RemoteClient.MAX_TORRENT && it[0] == 'd'.code.toByte() }
}
