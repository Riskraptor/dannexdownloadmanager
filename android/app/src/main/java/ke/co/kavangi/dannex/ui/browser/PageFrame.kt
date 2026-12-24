package ke.co.kavangi.dannex.ui.browser

import android.graphics.Rect
import android.view.ViewGroup
import android.view.accessibility.AccessibilityManager
import android.widget.FrameLayout
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.union
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import androidx.compose.ui.viewinterop.AndroidView
import ke.co.kavangi.dannex.browser.BarsMotion
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.PageView
import ke.co.kavangi.dannex.browser.Tab
import ke.co.kavangi.dannex.ui.oneui.reducedMotion
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.delay

/** The bars over a page, as they come and go: [open] is 1 while they show, 0 once they are away. */
@Stable
internal class BarsPlace {
    var shown by mutableStateOf(true)
    var open by mutableFloatStateOf(1f)
}

/**
 * A page and the bars over it. The web view keeps one size while the bars come and go: it slides
 * down by the top bar's height with it, in the same frame, so the page is never laid out again
 * and never jumps. A page shorter than the screen can't be scrolled to bring the bars back, so it
 * is laid out between them, and they stay. [top] and [bottom] are the bars (no [bottom]: the one
 * slim bar of a wide window).
 */
@Composable
internal fun PageFrame(
    b: Browser,
    t: Tab,
    place: BarsPlace,
    /** The bars stay whatever the page does (words are looked for in it). */
    keep: Boolean,
    /** Another page of the browser is over this one: the keyboard is that one's. */
    covered: Boolean,
    top: @Composable () -> Unit,
    bottom: (@Composable () -> Unit)?,
    over: @Composable BoxScope.() -> Unit,
) {
    val density = LocalDensity.current
    val still = reducedMotion()
    val status = WindowInsets.statusBars.union(WindowInsets.displayCutout).asPaddingValues().calculateTopPadding()
    val nav = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val ime = WindowInsets.ime.asPaddingValues().calculateBottomPadding()
    val typing = ime > nav && !covered
    val topPx = with(density) { TopBarHeight.toPx() }
    val bottomPx = if (bottom == null) 0f else with(density) { (BottomBarHeight + BottomBarGap + nav + 24.dp).toPx() }
    // With TalkBack the bars never leave: nothing that can be touched comes and goes.
    val context = LocalContext.current
    val fixed = remember(context) { context.getSystemService(AccessibilityManager::class.java)?.isTouchExplorationEnabled == true }
    val motion = remember(t, density) { with(density) { BarsMotion(down = 28.dp.roundToPx(), up = 20.dp.roundToPx()) } }

    fun lift(w: PageView?) {
        w?.translationY = topPx * place.open
    }
    val target = keep || (!typing && place.shown)
    LaunchedEffect(target, still) {
        val to = if (target) 1f else 0f
        if (still) {
            place.open = to
            lift(t.web)
        } else {
            animate(place.open, to, animationSpec = tween(220)) { v, _ ->
                place.open = v
                lift(t.web)
            }
        }
    }
    // Another page, or its end: the bars are there again.
    LaunchedEffect(t, t.url, t.failure) {
        motion.show()
        place.shown = true
    }
    LaunchedEffect(typing) {
        motion.resized(b.now())
        if (!typing) {
            motion.show()
            place.shown = true
        }
    }

    Box(Modifier.fillMaxSize().background(if (t.isPrivate) Ddm.colors.sky else Ddm.colors.page)) {
        BoxWithConstraints(Modifier.fillMaxSize().padding(top = status, bottom = if (covered) nav else max(nav, ime)).clipToBounds()) {
            val full = with(density) { maxHeight.roundToPx() }
            val between = (full - topPx - if (bottom == null) 0f else with(density) { (BottomBarHeight + BottomBarGap + 8.dp).toPx() }).toInt()
            val laid = if ((t.short || fixed) && !typing && between > 0) between else full
            // Measured once it has settled: a page grows while it loads.
            LaunchedEffect(t, t.progress, t.loading, t.url, full) {
                delay(if (t.loading) 500 else 250)
                val w = t.web ?: return@LaunchedEffect
                if (w.height > 0 && !typing) t.short = w.pageHeight <= full
            }
            key(t.id) {
                AndroidView(
                    factory = { c ->
                        FrameLayout(c).apply {
                            clipChildren = true
                            layoutParams = ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                        }
                    },
                    modifier = Modifier.fillMaxSize().onGloballyPositioned { at ->
                        val r = at.boundsInWindow()
                        b.pictures.clip = Rect(r.left.toInt(), (r.top + topPx).toInt(), r.right.toInt(), r.bottom.toInt())
                    },
                    update = { into ->
                        if (!b.show(t, into)) return@AndroidView
                        val w = t.web ?: return@AndroidView
                        lift(w)
                        if (w.layoutParams.height != laid) {
                            motion.resized(b.now())
                            w.layoutParams = w.layoutParams.apply { height = laid }
                        }
                        w.onSize = { motion.resized(b.now()) }
                        w.onScroll = { dy, y, range, touched ->
                            if (!t.short && !fixed && !typing && !keep && motion.scrolled(dy, y, range, touched, b.now())) place.shown = motion.shown
                        }
                    },
                    onRelease = { into -> b.hide(t, into) },
                )
            }
            over()
        }
        // Under the phone's own bar, over the page as it slides.
        Box(Modifier.fillMaxWidth().height(status).background(if (t.isPrivate) Ddm.colors.sky else Ddm.colors.page))
        Box(
            Modifier.fillMaxWidth().padding(top = status).clipToBounds(),
        ) { Box(Modifier.graphicsLayer { translationY = -topPx * (1f - place.open) }) { top() } }
        if (bottom != null && !typing) {
            Box(Modifier.align(Alignment.BottomCenter).graphicsLayer { translationY = bottomPx * (1f - place.open) }) { bottom() }
        }
    }
    DisposableEffect(t) {
        onDispose { b.pictures.clip = null }
    }
}
