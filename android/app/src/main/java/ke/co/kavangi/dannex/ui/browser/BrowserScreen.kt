package ke.co.kavangi.dannex.ui.browser

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.Scene

/**
 * The Browser tab: pages opened in Dannex itself, so what they hold can be saved. [openUrl] is an
 * address another part of the app asked to open ([onOpened] once it has been taken).
 */
@Composable
fun BrowserScreen(openUrl: String? = null, onOpened: () -> Unit = {}) {
    LargeTitleScreen(title = stringResource(R.string.tab_browser)) {
        item(key = "empty") {
            EmptyState(
                title = stringResource(R.string.browser_start_title),
                text = stringResource(R.string.browser_start_text),
                scene = Scene.SEARCH,
            )
        }
    }
}
