package ke.co.kavangi.dannex.ui.settings

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SnackHost
import ke.co.kavangi.dannex.ui.oneui.rememberSnackState
import ke.co.kavangi.dannex.ui.oneui.reducedMotion
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A group's summary on the main page: its settings that matter most, as they are now. */
@Composable
private fun catSummary(cat: Cat, e: Env): String = when (cat) {
    Cat.SAVING -> savingSummary(e)
    Cat.DOWNLOADS -> downloadsSummary(e)
    Cat.NETWORK -> networkSummary(e)
    Cat.BROWSER -> browserSummary(e)
    Cat.SHARING -> sharingSummary(e)
    Cat.COMPUTERS -> computersSummary(e)
    Cat.TORRENTS -> torrentsSummary(e)
    Cat.PLAYER -> playerSummary(e)
    Cat.NOTIFICATIONS -> notifySummary(e)
    Cat.APPEARANCE -> lookSummary(e)
    Cat.DATA -> dataSummary(e)
    Cat.ABOUT -> aboutSummary()
}

@Composable
private fun CatBadge(cat: Cat) = IconBadge(cat.icon, cat.tint ?: Ddm.colors.accent)

/**
 * Settings: a search over every setting, then the groups in a few cards, each with what its
 * main settings are now. Typing shows the settings found, each working where it is shown, under
 * its group's name (which opens the group).
 */
@Composable
fun SettingsScreen(nav: SettingsNav, onBack: () -> Unit) {
    val snacks = rememberSnackState()
    var asking by remember { mutableStateOf<Ask?>(null) }
    val env = rememberEnv(nav, snacks) { asking = it }
    val context = LocalContext.current
    var query by rememberSaveable { mutableStateOf("") }
    val res = context.resources
    val config = LocalConfiguration.current
    val found = remember(query, config) { SettingsSearch.find(query, CATALOG.filter { it.shown(context) }, res::getString) }
    // A folder picked before that can't be written to any more (a card taken out): said first.
    val lost = remember(env.s) { env.g.storage.lostFolders(env.s) }
    Box(Modifier.fillMaxSize()) {
        LargeTitleScreen(title = stringResource(R.string.settings_title), navigation = { BackButton(onBack) }) {
            item(key = "search", contentType = "search") { SearchField(query) { query = it } }
            if (query.isBlank()) {
                if (lost.isNotEmpty()) {
                    item(key = "lost", contentType = "card") {
                        Card {
                            OneRow(
                                title = stringResource(R.string.folder_lost_title, lost.joinToString(", ")),
                                summary = stringResource(R.string.folder_lost_text),
                                leading = { IconBadge(Icons.Rounded.Warning, Ddm.colors.bad) },
                                onClick = { nav.openCat(Cat.SAVING) },
                            )
                        }
                    }
                }
                Cat.CARDS.forEachIndexed { i, cats ->
                    item(key = "cards-$i", contentType = "card") {
                        Card {
                            cats.forEach { cat ->
                                OneRow(
                                    title = stringResource(cat.title),
                                    summary = catSummary(cat, env),
                                    leading = { CatBadge(cat) },
                                    onClick = { nav.openCat(cat) },
                                )
                            }
                        }
                    }
                }
            } else if (found.isEmpty()) {
                item(key = "none", contentType = "empty") {
                    EmptyState(
                        title = stringResource(R.string.settings_search_none_title, query.trim()),
                        text = stringResource(R.string.settings_search_none_text),
                        scene = Scene.SEARCH,
                    )
                }
            } else {
                // Grouped by where they live, the groups in the order the best match comes.
                found.groupBy { it.cat }.forEach { (cat, items) ->
                    item(key = "found-h-${cat.route}", contentType = "header") {
                        SectionHeader(stringResource(cat.title), trailing = {
                            ActionIcon(Icons.AutoMirrored.Rounded.KeyboardArrowRight, stringResource(R.string.settings_open_group, stringResource(cat.title))) { nav.openCat(cat) }
                        })
                    }
                    item(key = "found-${cat.route}", contentType = "card") {
                        Card { items.forEach { it.row(env) } }
                    }
                }
            }
        }
        SnackHost(snacks, Modifier.align(Alignment.BottomCenter))
    }
    AskHost(env, asking) { asking = null }
}

/** The search field under the title: a pill, its clear button once something is typed. */
@Composable
private fun SearchField(query: String, onChange: (String) -> Unit) {
    val c = Ddm.colors
    val focus = LocalFocusManager.current
    val hint = stringResource(R.string.settings_search_hint)
    Row(
        Readable.padding(horizontal = 12.dp, vertical = 6.dp).clip(CircleShape).background(c.card).heightIn(min = 52.dp).padding(start = 16.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Search, contentDescription = null, tint = c.textSecondary, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(12.dp))
        Box(Modifier.weight(1f).padding(vertical = 14.dp)) {
            if (query.isEmpty()) Text(hint, style = MaterialTheme.typography.bodyLarge, color = c.textSecondary)
            BasicTextField(
                value = query,
                onValueChange = onChange,
                singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = c.text),
                cursorBrush = SolidColor(c.accent),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { focus.clearFocus() }),
                modifier = Modifier.fillMaxWidth().semantics { contentDescription = hint },
            )
        }
        if (query.isNotEmpty()) {
            ActionIcon(Icons.Rounded.Close, stringResource(R.string.action_clear_search), tint = c.textSecondary) { onChange("") }
        } else {
            Spacer(Modifier.width(12.dp))
        }
    }
}

/**
 * One group's page: its settings by section, the rarely needed ones under Advanced at the end
 * (closed until opened, and remembered open while the page lives).
 */
@Composable
fun SettingsCategoryScreen(cat: Cat, nav: SettingsNav, onBack: () -> Unit) {
    val snacks = rememberSnackState()
    var asking by remember { mutableStateOf<Ask?>(null) }
    val env = rememberEnv(nav, snacks) { asking = it }
    val context = LocalContext.current
    val items = remember(cat) { CATALOG.filter { it.cat == cat && it.shown(context) } }
    val basic = items.filter { !it.advanced }
    val advanced = items.filter { it.advanced }
    var open by rememberSaveable(cat) { mutableStateOf(false) }
    val catTitle = stringResource(cat.title)
    Box(Modifier.fillMaxSize()) {
        LargeTitleScreen(title = catTitle, navigation = { BackButton(onBack) }) {
            sections(basic, catTitle, env, "b")
            if (advanced.isNotEmpty()) {
                item(key = "advanced", contentType = "card") {
                    val turn by animateFloatAsState(if (open) 180f else 0f, label = "advanced-turn")
                    Card(Modifier.padding(top = 14.dp)) {
                        OneRow(
                            title = stringResource(R.string.settings_advanced),
                            summary = if (open) stringResource(R.string.settings_advanced_hide) else pluralStringResource(R.plurals.settings_advanced_more, advanced.size, advanced.size),
                            leading = { IconBadge(Icons.Rounded.Tune, Ddm.colors.textSecondary) },
                            trailing = {
                                Icon(
                                    Icons.Rounded.ExpandMore,
                                    contentDescription = null,
                                    tint = Ddm.colors.textSecondary,
                                    modifier = Modifier.rotate(if (reducedMotion()) (if (open) 180f else 0f) else turn),
                                )
                            },
                            onClick = { open = !open },
                        )
                    }
                }
                if (open) sections(advanced, catTitle, env, "a")
            }
        }
        SnackHost(snacks, Modifier.align(Alignment.BottomCenter))
    }
    AskHost(env, asking) { asking = null }
}

/** [items] as cards by section, in the order they are listed; a section named as its group has no header. */
private fun androidx.compose.foundation.lazy.LazyListScope.sections(items: List<Item>, catTitle: String, env: Env, prefix: String) {
    items.groupBy { it.section }.forEach { (section, list) ->
        item(key = "$prefix-h-$section", contentType = "header") {
            val name = stringResource(section)
            if (name != catTitle) SectionHeader(name) else Spacer(Modifier.heightIn(min = 8.dp))
        }
        item(key = "$prefix-$section", contentType = "card") {
            Card { list.forEach { it.row(env) } }
        }
    }
}
