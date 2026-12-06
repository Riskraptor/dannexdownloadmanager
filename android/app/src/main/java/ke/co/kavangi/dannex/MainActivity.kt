package ke.co.kavangi.dannex

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.ui.AppNav
import ke.co.kavangi.dannex.ui.Opening
import ke.co.kavangi.dannex.ui.theme.DdmTheme

/**
 * The app: one activity, its screens in Compose. Opened from the launcher, from DDM's
 * notifications (at the download they are about), or with a pairing link.
 */
class MainActivity : ComponentActivity() {

    private var opening by mutableStateOf<Opening?>(null)

    /** Below Android 13: its screens in the language chosen in Settings → Appearance. */
    override fun attachBaseContext(newBase: android.content.Context) {
        super.attachBaseContext(ke.co.kavangi.dannex.core.AppLanguage.wrap(newBase))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        opening = Opening.of(intent)
        installIfAsked(intent)
        setContent {
            val settings by graph.settings.flow.collectAsStateWithLifecycle()
            val dark = when (settings.theme) {
                ThemeChoice.SYSTEM -> (resources.configuration.uiMode and android.content.res.Configuration.UI_MODE_NIGHT_MASK) ==
                    android.content.res.Configuration.UI_MODE_NIGHT_YES
                ThemeChoice.LIGHT -> false
                ThemeChoice.DARK -> true
            }
            androidx.compose.runtime.LaunchedEffect(dark) {
                val style = if (dark) SystemBarStyle.dark(android.graphics.Color.TRANSPARENT)
                else SystemBarStyle.light(android.graphics.Color.TRANSPARENT, android.graphics.Color.TRANSPARENT)
                enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
            }
            DdmTheme(settings.theme, settings.accent, settings.motion, settings.compact) {
                AppNav(opening = opening, onOpened = { opening = null })
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        opening = Opening.of(intent)
        installIfAsked(intent)
    }

    /** Opened from "DDM … is ready to install": the update installs at once (core/SelfUpdate.kt). */
    private fun installIfAsked(intent: Intent?) {
        if (intent?.action == ACTION_INSTALL_UPDATE) graph.selfUpdate.now()
    }

    companion object {
        const val ACTION_SHOW = "ke.co.kavangi.dannex.SHOW"
        const val ACTION_PAIR = "ke.co.kavangi.dannex.PAIR"
        const val ACTION_SEND_FILES = "ke.co.kavangi.dannex.SEND_FILES"
        /** Opens the add-a-download sheet (the widget, the Quick Settings tile). */
        const val ACTION_ADD = "ke.co.kavangi.dannex.ADD"
        /** Installs the update that is ready (its notification). */
        const val ACTION_INSTALL_UPDATE = "ke.co.kavangi.dannex.INSTALL_UPDATE"
        const val EXTRA_PLAY = "play"
        const val EXTRA_DOWNLOAD = "download"
        const val EXTRA_TORRENT = "torrent"
        const val EXTRA_COMPUTER = "computer"
        const val EXTRA_LINK = "link"
        const val EXTRA_TAB = "tab"
    }
}
