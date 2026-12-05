package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.theme.CardShape
import ke.co.kavangi.dannex.ui.theme.Ddm

/*
 * Waiting, drawn. A wait whose answer has a shape (a list, a card, a page) shows that shape with
 * one soft light crossing it, then resting; a wait with nothing to show yet (a player starting)
 * gets the comet going round a quiet ring. One clock for every skeleton on screen, so their light
 * crosses together from the reading start; Android's "Remove animations" keeps the shapes and
 * stops the light; nothing runs while DDM isn't on screen (Compose's frame clock stops with the
 * window).
 */

/** The light crossing a skeleton, then its rest before it crosses again. */
private const val SWEEP_MS = 1_500L
private const val REST_MS = 800L
private const val CYCLE_MS = SWEEP_MS + REST_MS

/** The comet's turn round its ring. */
private const val ORBIT_MS = 1_800L

/** The skeletons' clock, 0..1 through one cycle, shared by every skeleton under a [Shimmering]. */
private val LocalShimmer = compositionLocalOf<State<Float>?> { null }

/** A clock that turns [periodMs] by [periodMs] on the frame clock (frames' time, shared by every clock on screen). */
@Composable
private fun frameClock(periodMs: Long): State<Float> = produceState(0f, periodMs) {
    while (true) withFrameMillis { value = (it % periodMs).toFloat() / periodMs }
}

@Composable
private fun shimmerClock(): State<Float>? {
    if (reducedMotion()) return null
    return LocalShimmer.current ?: frameClock(CYCLE_MS)
}

/** One clock for the skeletons in [content] (a screen's skeleton list): their light crosses as one. */
@Composable
fun Shimmering(content: @Composable () -> Unit) {
    val clock = shimmerClock()
    if (clock == null || clock === LocalShimmer.current) content() else CompositionLocalProvider(LocalShimmer provides clock, content = content)
}

/**
 * A block of a skeleton: the content's shape in the track's colour, a soft light crossing the
 * screen over it (the band is the screen's, so the bones of a row light up one after the other),
 * fading in when it comes.
 */
@Composable
fun Bone(modifier: Modifier, shape: Shape = CircleShape) {
    val c = Ddm.colors
    val still = reducedMotion()
    val clock = shimmerClock()
    // Where the bone starts in the window, and the window's width, read as it draws (never a
    // recomposition): the light crosses the window, whatever its size (split screen, a fold).
    val at = remember { FloatArray(2) }
    val shine = if (c.dark) Color.White.copy(alpha = 0.07f) else Color.White.copy(alpha = 0.72f)
    val appear = remember { Animatable(if (still) 1f else 0f) }
    LaunchedEffect(Unit) { appear.animateTo(1f, tween(280, easing = FastOutSlowInEasing)) }
    Box(
        modifier
            .onPlaced {
                at[0] = it.positionInRoot().x
                at[1] = it.findRootCoordinates().size.width.toFloat()
            }
            .graphicsLayer { alpha = appear.value }
            .clip(shape)
            .drawBehind {
                drawRect(c.track)
                val t = clock?.value ?: return@drawBehind
                val sweep = t * CYCLE_MS / SWEEP_MS
                if (sweep >= 1f) return@drawBehind
                val screen = at[1]
                if (screen <= 0f) return@drawBehind
                val band = screen * 0.5f
                val across = -band + (screen + band * 2) * FastOutSlowInEasing.transform(sweep)
                val x = (if (layoutDirection == LayoutDirection.Rtl) screen - across else across) - at[0]
                drawRect(Brush.horizontalGradient(listOf(Color.Transparent, shine, Color.Transparent), x - band / 2, x + band / 2))
            },
    )
}

/**
 * Skeletons that stand for one thing coming (a page, a card): one clock for their light, and
 * read as one "Loading…" by TalkBack (the bones are only a picture).
 */
@Composable
fun Waiting(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val label = stringResource(R.string.loading)
    Shimmering {
        Column(
            modifier.clearAndSetSemantics {
                contentDescription = label
                progressBarRangeInfo = ProgressBarRangeInfo.Indeterminate
            },
            content = content,
        )
    }
}

/** A download row while the list loads: its kind's square, its name, its bar, its line. */
@Composable
fun SkeletonRow(modifier: Modifier = Modifier, bar: Boolean = true) = Shimmering {
    Row(modifier.fillMaxWidth().padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Bone(Modifier.size(46.dp), RoundedCornerShape(15.dp))
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(9.dp)) {
            Bone(Modifier.fillMaxWidth(0.78f).height(13.dp))
            if (bar) Bone(Modifier.fillMaxWidth().height(6.dp))
            Bone(Modifier.fillMaxWidth(0.46f).height(10.dp))
        }
    }
}

/**
 * A search result while the computer is asked: its kind's square, its name on two lines, its
 * swarm's dot and line. [index] varies the names' lengths, as real names do.
 */
@Composable
fun SkeletonHit(modifier: Modifier = Modifier, index: Int = 0) = Shimmering {
    val first = floatArrayOf(0.92f, 0.84f, 0.96f, 0.78f, 0.88f, 0.82f)[index % 6]
    val second = floatArrayOf(0.48f, 0.0f, 0.62f, 0.36f, 0.0f, 0.54f)[index % 6]
    Row(modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Bone(Modifier.size(46.dp), RoundedCornerShape(15.dp))
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(7.dp)) {
            Bone(Modifier.fillMaxWidth(first).height(12.dp))
            if (second > 0f) Bone(Modifier.fillMaxWidth(second).height(12.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Bone(Modifier.size(8.dp))
                Spacer(Modifier.width(6.dp))
                Bone(Modifier.fillMaxWidth(0.52f).height(9.dp))
            }
        }
    }
}

/** A file of a list while it comes (a torrent's, a result's): its square, its name, its size. */
@Composable
fun SkeletonFile(modifier: Modifier = Modifier, index: Int = 0) = Shimmering {
    val name = floatArrayOf(0.72f, 0.58f, 0.84f, 0.64f)[index % 4]
    Row(modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
        Bone(Modifier.size(40.dp), RoundedCornerShape(13.dp))
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Bone(Modifier.fillMaxWidth(name).height(12.dp))
            Bone(Modifier.width(56.dp).height(9.dp))
        }
    }
}

/** A computer's three figures while its first answer comes (the tiles [ComputerFigures] draws). */
@Composable
fun SkeletonFigures(modifier: Modifier = Modifier) = Shimmering {
    Row(modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        repeat(3) { Bone(Modifier.weight(1f).height(44.dp), RoundedCornerShape(14.dp)) }
    }
}

/** A line of words while they come, [fraction] of the width. */
@Composable
fun SkeletonLine(fraction: Float, modifier: Modifier = Modifier, height: Dp = 12.dp) = Bone(modifier.fillMaxWidth(fraction).height(height))

/** A computer's card while it is asked: its picture, name, state and figures. */
@Composable
fun SkeletonComputer(modifier: Modifier = Modifier) = Shimmering {
    Column(Readable.then(modifier).padding(horizontal = 12.dp, vertical = 6.dp)) {
        Column(
            Modifier.fillMaxWidth().clip(CardShape).background(Ddm.colors.card).padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Bone(Modifier.size(52.dp), RoundedCornerShape(17.dp))
                Spacer(Modifier.width(14.dp))
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Bone(Modifier.width(150.dp).height(14.dp))
                    Bone(Modifier.width(110.dp).height(10.dp))
                }
            }
            SkeletonFigures()
        }
    }
}

/**
 * A wait with nothing to show the shape of yet (a player starting, a page being looked at): the
 * comet going round a quiet ring, its tail thinning behind it; the other way round in
 * right-to-left languages. Still, with no animations: the ring, the comet at its top right.
 */
@Composable
fun CometOrbit(modifier: Modifier = Modifier, size: Dp = 56.dp, stroke: Dp = 3.dp, track: Color = Ddm.colors.track) {
    val c = Ddm.colors
    val turn = if (reducedMotion()) null else frameClock(ORBIT_MS)
    val label = stringResource(R.string.loading)
    Canvas(
        modifier.size(size).semantics {
            contentDescription = label
            progressBarRangeInfo = ProgressBarRangeInfo.Indeterminate
        },
    ) {
        val w = stroke.toPx()
        // Room round the ring for the head's glow.
        val r = this.size.minDimension / 2 - w * 2.2f
        val center = Offset(this.size.width / 2, this.size.height / 2)
        drawCircle(track, r, center, style = Stroke(w))
        val t = turn?.value ?: 0.125f
        val tail = 120f
        val flip = if (layoutDirection == LayoutDirection.Rtl) -1f else 1f
        scale(flip, 1f, center) {
            // The head at angle 0 of the turned canvas; its tail behind it, on the ring.
            rotate(-90f + 360f * t, center) {
                drawArc(
                    Brush.sweepGradient(
                        0f to Color.Transparent,
                        (1f - tail / 360f) to c.ember.copy(alpha = 0f),
                        (1f - tail / 720f) to c.ember.copy(alpha = 0.7f),
                        1f to c.amber,
                        center = center,
                    ),
                    startAngle = -tail,
                    sweepAngle = tail,
                    useCenter = false,
                    topLeft = Offset(center.x - r, center.y - r),
                    size = Size(r * 2, r * 2),
                    style = Stroke(w, cap = StrokeCap.Butt),
                )
                cometHead(c, Offset(center.x + r, center.y), w)
            }
        }
    }
}
