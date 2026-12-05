package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.rounded.Menu
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.ui.theme.Ddm
import androidx.compose.material3.MaterialTheme

/** The small bar's height, under the status bar. */
val ToolbarHeight = 56.dp

/**
 * One UI's screen: a large title in the upper part of a tall screen (where the eye goes, while
 * the content sits low, where the thumb reaches), which collapses into the small bar as the list
 * scrolls, and snaps open or shut rather than stopping half way. Short or landscape screens
 * show the small bar only. Content is centred and held to a readable width on tablets.
 *
 * A screen opened from another one (it has [navigation], a back button) has One UI 9's header
 * instead: its title small at the start beside the back button, and once the content scrolls,
 * the title goes and the back button floats on its own round background. A tab's screen may have
 * a [navigation] button too (a selection's Close) without becoming one: [subScreen] keeps its
 * header, so nothing below moves when the button comes or goes.
 */
@Composable
fun LargeTitleScreen(
    title: String,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    navigation: (@Composable () -> Unit)? = null,
    subScreen: Boolean = navigation != null,
    actions: @Composable RowScope.() -> Unit = {},
    state: LazyListState = rememberLazyListState(),
    bottomSpace: Dp = 0.dp,
    content: LazyListScope.() -> Unit,
) {
    val c = Ddm.colors
    val density = LocalDensity.current
    val top = WindowInsets.statusBars.union(WindowInsets.displayCutout).asPaddingValues().calculateTopPadding()
    val bottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    BoxWithConstraints(modifier.fillMaxSize().background(c.page)) {
        val tall = maxHeight >= 560.dp && !subScreen
        val sub = subScreen
        // One UI's viewing area, kept modest: about a fifth of the screen, so the content starts
        // high (a big empty band above a list is what the person sees first otherwise).
        val readable = Modifier.widthIn(max = 720.dp).fillMaxWidth()
        val expanded = if (tall) (maxHeight * 0.2f).coerceIn(120.dp, 190.dp) else ToolbarHeight
        val travel = with(density) { (expanded - ToolbarHeight).toPx() }.coerceAtLeast(1f)
        val fraction by remember(travel) {
            derivedStateOf {
                when {
                    !tall -> 1f
                    state.firstVisibleItemIndex > 0 -> 1f
                    else -> (state.firstVisibleItemScrollOffset / travel).coerceIn(0f, 1f)
                }
            }
        }
        // Let go half way: the title opens or closes the rest of the way.
        LaunchedEffect(state.isScrollInProgress, tall) {
            if (!tall || state.isScrollInProgress) return@LaunchedEffect
            if (state.firstVisibleItemIndex == 0) {
                val off = state.firstVisibleItemScrollOffset
                if (off in 1 until travel.toInt()) {
                    if (off < travel / 2) state.animateScrollToItem(0, 0) else state.animateScrollToItem(0, travel.toInt())
                }
            }
        }
        LazyColumn(
            state = state,
            modifier = Modifier.fillMaxSize(),
            horizontalAlignment = Alignment.CenterHorizontally,
            contentPadding = PaddingValues(bottom = bottom + bottomSpace + 16.dp),
        ) {
            item(key = "large-title", contentType = "header") {
                Box(
                    Modifier.fillMaxWidth().height(top + expanded),
                    contentAlignment = Alignment.BottomCenter,
                ) {
                    if (tall) {
                        // Its height kept when the subtitle goes or wraps (a selection's count in
                        // its place): the title doesn't step down.
                        // The title at the reading start, in the marquee's condensed voice, its
                        // subtitle under it: a sign over the list rather than a centred caption.
                        Column(
                            readable
                                .neverShrink()
                                .padding(start = 26.dp, end = 26.dp, bottom = 16.dp)
                                .graphicsLayer { alpha = (1f - fraction * 1.6f).coerceIn(0f, 1f) },
                            horizontalAlignment = Alignment.Start,
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                title,
                                style = MaterialTheme.typography.displaySmall,
                                textAlign = TextAlign.Start,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.semantics { heading() },
                            )
                            if (!subtitle.isNullOrEmpty()) {
                                Text(
                                    subtitle,
                                    style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"),
                                    color = c.textSecondary,
                                    textAlign = TextAlign.Start,
                                    maxLines = 2,
                                )
                            }
                        }
                    }
                }
            }
            item(key = "large-title-content-start", contentType = "spacer") { Spacer(readable.height(4.dp)) }
            content()
        }
        // Content scrolled under the status bar fades into the page, so the bar's icons stay legible.
        Box(
            Modifier.fillMaxWidth().height(top + 10.dp).background(
                androidx.compose.ui.graphics.Brush.verticalGradient(listOf(c.page.copy(alpha = 0.92f), c.page.copy(alpha = 0f))),
            ),
        )
        // The small bar: back, the title once the large one has gone, the actions.
        val scrolled by remember { derivedStateOf { state.firstVisibleItemIndex > 0 || state.firstVisibleItemScrollOffset > 8 } }
        val smallAlpha by animateFloatAsState(
            when {
                sub -> if (scrolled) 0f else 1f
                fraction > 0.75f -> 1f
                else -> 0f
            },
            label = "toolbar-title",
        )
        val bubble by animateFloatAsState(if (sub && scrolled) 1f else 0f, label = "back-bubble")
        Box(
            Modifier
                .fillMaxWidth()
                .background(
                    when {
                        sub -> c.page.copy(alpha = 1f - bubble)
                        tall -> c.page.copy(alpha = fraction.coerceIn(0f, 1f))
                        else -> c.page
                    },
                )
                .padding(top = top)
                .height(ToolbarHeight),
        ) {
            Row(
                Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal)).padding(horizontal = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val openPanel = ke.co.kavangi.dannex.ui.LocalOpenPanel.current
                when {
                    navigation != null && sub -> Box(
                        Modifier
                            .padding(start = 4.dp)
                            .shadow((6 * bubble).dp, androidx.compose.foundation.shape.CircleShape)
                            .clip(androidx.compose.foundation.shape.CircleShape)
                            .background(c.raised.copy(alpha = bubble)),
                    ) { navigation() }
                    navigation != null -> Box(Modifier.padding(start = 4.dp)) { navigation() }
                    // A tab's bar on a phone: the side panel opens from the top left, as One UI's.
                    openPanel != null -> androidx.compose.material3.IconButton(onClick = openPanel) {
                        androidx.compose.material3.Icon(
                            androidx.compose.material.icons.Icons.Rounded.Menu,
                            tint = c.text,
                            contentDescription = androidx.compose.ui.res.stringResource(ke.co.kavangi.dannex.R.string.action_open_panel),
                        )
                    }
                    else -> Spacer(Modifier.padding(start = 16.dp))
                }
                Text(
                    title,
                    style = if (sub) MaterialTheme.typography.titleLarge.copy(fontWeight = androidx.compose.ui.text.font.FontWeight.Bold) else MaterialTheme.typography.titleLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f).padding(start = 4.dp).graphicsLayer { alpha = smallAlpha },
                )
                actions()
            }
        }
    }
}
