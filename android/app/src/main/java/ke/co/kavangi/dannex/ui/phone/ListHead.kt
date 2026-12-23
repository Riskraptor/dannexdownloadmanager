package ke.co.kavangi.dannex.ui.phone

import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Sort
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.ListSort
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.FilterChip
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A chip's name. */
private val Filter.label: Int
    get() = when (this) {
        Filter.ALL -> R.string.filter_all
        Filter.UNFINISHED -> R.string.filter_unfinished
        Filter.FAILED -> R.string.filter_failed
        Filter.DONE -> R.string.filter_done
        Filter.TORRENTS -> R.string.filter_torrents
        Filter.VIDEOS -> R.string.filter_videos
        Filter.MUSIC -> R.string.filter_music
        Filter.PICTURES -> R.string.filter_pictures
        Filter.APPS -> R.string.filter_apps
        Filter.DOCUMENTS -> R.string.filter_documents
    }

/**
 * The list's chips, each with how many it has (one with nothing in it isn't offered, the main
 * three aside), and at the end, always in reach, the order of the list.
 */
@Composable
fun ListChips(ui: PhoneUi, onFilter: (Filter) -> Unit, onSort: () -> Unit, modifier: Modifier = Modifier) {
    Row(Readable.then(modifier).padding(top = 4.dp, end = 8.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
        val scroll = rememberScrollState()
        Row(Modifier.weight(1f).fadingEnds(scroll).horizontalScroll(scroll).padding(start = 16.dp, end = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Filter.entries.forEach { f ->
                val n = ui.counts[f] ?: 0
                if (f.always || n > 0 || ui.filter == f) FilterChip(stringResource(f.label), ui.filter == f, count = n) { onFilter(f) }
            }
        }
        val own = ui.sort != ListSort.ADDED || ui.reversed
        ActionIcon(
            Icons.AutoMirrored.Rounded.Sort, stringResource(R.string.action_sort), tint = if (own) Ddm.colors.accent else Ddm.colors.textSecondary, onClick = onSort,
        )
    }
}

/** A row that scrolls sideways fades at its end while more lies beyond (and at its start once moved), rather than cutting a chip in two. */
private fun Modifier.fadingEnds(scroll: ScrollState): Modifier =
    graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
        drawContent()
        val w = 32.dp.toPx().coerceAtMost(size.width / 3)
        val rtl = layoutDirection == LayoutDirection.Rtl
        fun fade(right: Boolean) = drawRect(
            Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), startX = if (right) size.width - w else w, endX = if (right) size.width else 0f),
            topLeft = Offset(if (right) size.width - w else 0f, 0f), size = Size(w, size.height), blendMode = BlendMode.DstIn,
        )
        // Forward is to the right in left-to-right languages, to the left in right-to-left ones.
        if (scroll.canScrollForward) fade(right = !rtl)
        if (scroll.canScrollBackward) fade(right = rtl)
    }

private val ListSort.label: Int
    get() = when (this) {
        ListSort.ADDED -> R.string.sort_added
        ListSort.NAME -> R.string.sort_name
        ListSort.SIZE -> R.string.sort_size
        ListSort.SPEED -> R.string.sort_speed
    }

/** The list's heading when it isn't by day. */
@Composable
fun sortHeading(sort: ListSort): String = stringResource(
    when (sort) {
        ListSort.ADDED -> R.string.sort_added
        ListSort.NAME -> R.string.sorted_name
        ListSort.SIZE -> R.string.sorted_size
        ListSort.SPEED -> R.string.sorted_speed
    },
)

/** The order of the list: kept, and applied as it is picked. */
@Composable
fun SortDialog(sort: ListSort, reversed: Boolean, onDismiss: () -> Unit, onPick: (ListSort, Boolean) -> Unit) {
    OneDialog(onDismiss = onDismiss, title = stringResource(R.string.sort_title), buttons = listOf(DialogButton(stringResource(R.string.action_close), onClick = onDismiss))) {
        SortRows(sort, reversed, onPick)
    }
}

@Composable
internal fun SortRows(sort: ListSort, reversed: Boolean, onPick: (ListSort, Boolean) -> Unit) {
    ListSort.entries.forEach { s ->
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(14.dp)).selectable(selected = s == sort, role = Role.RadioButton) { onPick(s, reversed) },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RadioButton(selected = s == sort, onClick = null, colors = RadioButtonDefaults.colors(selectedColor = Ddm.colors.accent), modifier = Modifier.padding(12.dp))
            Text(stringResource(s.label), style = MaterialTheme.typography.bodyLarge)
        }
    }
    Divider(Modifier.padding(vertical = 4.dp))
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(14.dp)).toggleable(value = reversed, role = Role.Checkbox) { onPick(sort, it) },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(
            checked = reversed, onCheckedChange = null, modifier = Modifier.padding(12.dp),
            colors = CheckboxDefaults.colors(checkedColor = Ddm.colors.accent, checkmarkColor = Ddm.colors.onAccent),
        )
        Text(stringResource(R.string.sort_reversed), style = MaterialTheme.typography.bodyLarge)
    }
}

/** The search in the list: what is typed filters it at once; the cross closes it. */
@Composable
fun ListSearch(query: String, onQuery: (String) -> Unit, onClose: () -> Unit, modifier: Modifier = Modifier, focused: Boolean = true) {
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    // The field keeps its own words: the list answers a moment later, the typing never waits for it.
    var text by remember { mutableStateOf(query) }
    if (focused) LaunchedEffect(Unit) { runCatching { focus.requestFocus() } }
    val c = Ddm.colors
    OutlinedTextField(
        value = text,
        onValueChange = {
            text = it
            onQuery(it)
        },
        singleLine = true,
        placeholder = { Text(stringResource(R.string.list_search_hint)) },
        leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null, tint = c.textSecondary) },
        trailingIcon = { ActionIcon(Icons.Rounded.Close, stringResource(R.string.list_search_close), onClick = onClose) },
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { keyboard?.hide() }),
        shape = CircleShape,
        colors = OutlinedTextFieldDefaults.colors(
            focusedBorderColor = c.accent, unfocusedBorderColor = c.divider, cursorColor = c.accent, focusedContainerColor = c.card, unfocusedContainerColor = c.card,
        ),
        modifier = Readable.then(modifier).padding(horizontal = 16.dp, vertical = 4.dp).focusRequester(focus).testTag("list-search"),
    )
}
