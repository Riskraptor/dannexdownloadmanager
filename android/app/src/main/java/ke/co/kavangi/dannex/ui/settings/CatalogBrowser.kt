package ke.co.kavangi.dannex.ui.settings

import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.webkit.WebViewFeature
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.BrowserSettings
import ke.co.kavangi.dannex.browser.OpensLinks
import ke.co.kavangi.dannex.browser.SearchEngine
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.browser.forget
import ke.co.kavangi.dannex.browser.has
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.ui.browser.ClearDialog
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow

/** Settings → Browser. Its settings are kept in a file of their own (browser/BrowserSettings.kt). */

@Composable
private fun browserNow(e: Env): BrowserSettings = e.g.browserSettings.flow.collectAsStateWithLifecycle().value

private fun Env.browser(change: (BrowserSettings) -> BrowserSettings) {
    launch { g.browserSettings.update(change) }
}

@Composable
internal fun browserSummary(e: Env): String = browserNow(e).let {
    stringResource(if (it.shield) R.string.browser_set_sum else R.string.browser_set_sum_down, it.engine.title)
}

/** The shield's lists: how old they are, and fetching them now. */
@Composable
private fun ListsRow(e: Env) {
    val at = browserNow(e).listsAt
    val shield = e.g.browser.shield
    val state by shield.state.collectAsStateWithLifecycle()
    var busy by remember { mutableStateOf(false) }
    val done = stringResource(R.string.browser_set_lists_done)
    val failed = stringResource(R.string.browser_set_lists_failed)
    OneRow(
        stringResource(R.string.browser_set_lists),
        summary = when {
            state == Shield.State.ABSENT -> stringResource(R.string.browser_shield_absent)
            busy || state == Shield.State.FETCHING -> stringResource(R.string.browser_shield_fetching)
            at > 0 && state == Shield.State.UP -> stringResource(R.string.browser_set_lists_at, DateUtils.formatDateTime(e.context, at, DateUtils.FORMAT_SHOW_DATE))
            else -> stringResource(R.string.browser_set_lists_none)
        } + "\n" + stringResource(R.string.browser_set_lists_note),
        enabled = state != Shield.State.ABSENT && !busy && state != Shield.State.FETCHING,
        onClick = {
            busy = true
            e.launch {
                val ok = shield.update()
                busy = false
                e.say(if (ok) done else failed)
            }
        },
    )
}

@Composable
private fun ClearRow(e: Env) {
    var asking by remember { mutableStateOf(false) }
    val cleared = stringResource(R.string.browser_set_cleared)
    NavRow(stringResource(R.string.browser_clear_title), stringResource(R.string.browser_set_clear_text)) { asking = true }
    if (asking) {
        ClearDialog(onDismiss = { asking = false }) { since, sites ->
            asking = false
            e.g.browser.forget(since, sites)
            e.say(cleared)
        }
    }
}

/** Dannex for the web links of other apps; Android itself is asked as it is turned on. */
@Composable
private fun OpensRow(e: Env) {
    // The person may have answered in the phone's settings meanwhile.
    var looked by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { looked++ }
    val on = remember(looked) { OpensLinks.on(e.context) }
    val theOne = remember(looked) { OpensLinks.isTheOne(e.context) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { looked++ }
    SwitchRow(
        stringResource(R.string.browser_set_opens), on,
        { want ->
            OpensLinks.set(e.context, want)
            looked++
            if (want) OpensLinks.ask(e.context)?.let { runCatching { ask.launch(it) } }
        },
        summary = stringResource(if (theOne) R.string.browser_set_opens_is else R.string.browser_set_opens_text),
    )
    if (on && !theOne) {
        val question = remember(looked) { OpensLinks.ask(e.context) }
        if (question != null) NavRow(stringResource(R.string.browser_set_opens_could)) { runCatching { ask.launch(question) } }
    }
}

internal val BROWSER_ITEMS = listOf(
    Item("browser_engine", Cat.BROWSER, R.string.browser_set_engine, R.string.browser_set_pages, words = listOf(R.string.browser_set_engine_note)) { e ->
        val title = stringResource(R.string.browser_set_engine)
        val note = stringResource(R.string.browser_set_engine_note)
        val now = browserNow(e).engine
        ValueRow(title, now.title) {
            e.ask(Ask.Pick(title, SearchEngine.entries.map { it to it.title }, now, note) { v -> e.browser { it.copy(engine = v) } })
        }
    },
    Item("browser_suggest", Cat.BROWSER, R.string.browser_set_suggest, R.string.browser_set_pages, words = listOf(R.string.browser_set_suggest_text)) { e ->
        SwitchRow(stringResource(R.string.browser_set_suggest), browserNow(e).suggest, { v -> e.browser { it.copy(suggest = v) } }, summary = stringResource(R.string.browser_set_suggest_text))
    },
    Item("browser_text", Cat.BROWSER, R.string.browser_set_text, R.string.browser_set_pages) { e ->
        val title = stringResource(R.string.browser_set_text)
        val now = browserNow(e).textSize
        ValueRow(title, "$now%") {
            e.ask(Ask.Steps(title, BrowserSettings.TEXT_SIZES, now, { "$it%" }) { v -> e.browser { it.copy(textSize = v) } })
        }
    },
    Item("browser_dark", Cat.BROWSER, R.string.browser_set_dark, R.string.browser_set_pages, words = listOf(R.string.browser_set_dark_text)) { e ->
        val can = remember { has(WebViewFeature.ALGORITHMIC_DARKENING) }
        SwitchRow(
            stringResource(R.string.browser_set_dark), can && browserNow(e).darkPages, { v -> e.browser { it.copy(darkPages = v) } },
            summary = stringResource(if (can) R.string.browser_set_dark_text else R.string.browser_set_dark_not), enabled = can,
        )
    },
    Item("browser_tabs", Cat.BROWSER, R.string.browser_set_tabs, R.string.browser_set_pages, words = listOf(R.string.browser_set_tabs_text)) { e ->
        SwitchRow(stringResource(R.string.browser_set_tabs), browserNow(e).keepTabs, { v -> e.browser { it.copy(keepTabs = v) } }, summary = stringResource(R.string.browser_set_tabs_text))
    },
    Item("browser_shield", Cat.BROWSER, R.string.browser_shield, R.string.browser_shield, words = listOf(R.string.browser_set_shield_text)) { e ->
        SwitchRow(stringResource(R.string.browser_shield), browserNow(e).shield, { v -> e.browser { it.copy(shield = v) } }, summary = stringResource(R.string.browser_set_shield_text))
    },
    Item("browser_hides", Cat.BROWSER, R.string.browser_set_hides, R.string.browser_shield, words = listOf(R.string.browser_set_hides_text)) { e ->
        val s = browserNow(e)
        SwitchRow(
            stringResource(R.string.browser_set_hides), s.shieldHides, { v -> e.browser { it.copy(shieldHides = v) } },
            summary = stringResource(R.string.browser_set_hides_text), enabled = s.shield,
        )
    },
    Item("browser_lists", Cat.BROWSER, R.string.browser_set_lists, R.string.browser_shield, words = listOf(R.string.browser_set_lists_note)) { e -> ListsRow(e) },
    Item("browser_history", Cat.BROWSER, R.string.browser_set_history, R.string.browser_set_private, words = listOf(R.string.browser_set_history_text)) { e ->
        SwitchRow(stringResource(R.string.browser_set_history), browserNow(e).history, { v -> e.browser { it.copy(history = v) } }, summary = stringResource(R.string.browser_set_history_text))
    },
    Item("browser_days", Cat.BROWSER, R.string.browser_set_days, R.string.browser_set_private, words = listOf(R.string.browser_set_days_all)) { e ->
        val title = stringResource(R.string.browser_set_days)
        val all = stringResource(R.string.browser_set_days_all)
        val res = e.context.resources
        val s = browserNow(e)
        val label = { v: Int -> if (v == 0) all else res.getQuantityString(R.plurals.browser_set_days_n, v, Formats(e.context).count(v.toLong())) }
        ValueRow(title, label(s.historyDays), enabled = s.history) {
            e.ask(Ask.Steps(title, BrowserSettings.HISTORY_DAYS, s.historyDays, label) { v -> e.browser { it.copy(historyDays = v) } })
        }
    },
    Item("browser_clear", Cat.BROWSER, R.string.browser_clear_title, R.string.browser_set_private, words = listOf(R.string.browser_clear_sites, R.string.browser_set_clear_text)) { e -> ClearRow(e) },
    Item("browser_forget", Cat.BROWSER, R.string.browser_set_forget, R.string.browser_set_private, advanced = true, words = listOf(R.string.browser_set_forget_text)) { e ->
        SwitchRow(stringResource(R.string.browser_set_forget), browserNow(e).forgetSites, { v -> e.browser { it.copy(forgetSites = v) } }, summary = stringResource(R.string.browser_set_forget_text))
    },
    Item("browser_opens", Cat.BROWSER, R.string.browser_set_opens, R.string.browser_set_links, words = listOf(R.string.browser_set_opens_text, R.string.browser_set_opens_is)) { e -> OpensRow(e) },
)
