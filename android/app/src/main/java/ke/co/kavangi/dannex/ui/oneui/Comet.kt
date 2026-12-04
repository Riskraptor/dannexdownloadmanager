package ke.co.kavangi.dannex.ui.oneui

import android.provider.Settings
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.DdmColors
import kotlin.math.cos
import kotlin.math.sin

/*
 * The comet: DDM's one moving thing. A download's progress is drawn as a comet crossing its bar
 * (a cream head, an amber and ember tail, a glint running through it faster as the download
 * goes faster); the moments worth noticing (a file done, a file arrived, a computer paired) get
 * one spark. Android's "Remove animations" keeps the colours and stops the motion.
 */

/** Whether the person asked Android for no animations (Accessibility, Remove animations). */
val LocalReducedMotion = compositionLocalOf<Boolean?> { null }

@Composable
fun reducedMotion(): Boolean {
    LocalReducedMotion.current?.let { return it }
    val context = LocalContext.current
    return remember(context) {
        runCatching { Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }.getOrDefault(false)
    }
}

/** How a bar's work goes: it decides the comet's colour and whether it moves. */
enum class Flow { RUNNING, WAITING, PAUSED, ERROR, DONE }

/**
 * A download's (or a send's) progress as a comet: [progress] 0..1, null while its size isn't
 * known (a comet then crosses the bar again and again). [pace] 0..1 (how fast it goes, against
 * a good connection) quickens the glint. Mirrored in right-to-left languages.
 */
@Composable
fun CometProgress(
    progress: Float?,
    flow: Flow,
    modifier: Modifier = Modifier,
    height: Dp = 6.dp,
    pace: Float = 0.5f,
    track: Color = Ddm.colors.track,
) {
    val c = Ddm.colors
    val still = reducedMotion()
    val p by animateFloatAsState((progress ?: 0f).coerceIn(0f, 1f), spring(stiffness = 120f), label = "comet-progress")
    val moving = !still && flow == Flow.RUNNING
    val period = (2_600 - 1_600 * pace.coerceIn(0f, 1f)).toInt()
    val t = rememberInfiniteTransition(label = "comet")
    val phase by if (moving) {
        t.animateFloat(0f, 1f, infiniteRepeatable(tween(if (progress == null) 1_500 else period, easing = LinearEasing)), label = "comet-phase")
    } else {
        remember { androidx.compose.runtime.mutableFloatStateOf(0.62f) }
    }
    val breath by if (!still && flow == Flow.WAITING) {
        t.animateFloat(0.35f, 0.75f, infiniteRepeatable(tween(1_300), RepeatMode.Reverse), label = "comet-wait")
    } else {
        remember { androidx.compose.runtime.mutableFloatStateOf(0.55f) }
    }
    Canvas(
        modifier
            .fillMaxWidth()
            .height(height)
            .semantics {
                progressBarRangeInfo = if (progress == null) ProgressBarRangeInfo.Indeterminate else ProgressBarRangeInfo(progress.coerceIn(0f, 1f), 0f..1f)
            },
    ) {
        mirrored {
            val h = size.height
            val r = CornerRadius(h / 2, h / 2)
            drawRoundRect(track, cornerRadius = r)
            if (progress == null && flow == Flow.RUNNING) {
                // Its size unknown: a comet crossing the bar.
                val w = size.width * 0.38f
                val x = -w + (size.width + w) * phase
                drawRoundRect(c.cometTail(x, x + w), topLeft = Offset(x, 0f), size = Size(w, h), cornerRadius = r)
                head(c, Offset(x + w - h / 2, h / 2), h)
                return@mirrored
            }
            val fill = (size.width * p).coerceAtLeast(if (p > 0f) h else 0f)
            if (fill <= 0f) return@mirrored
            when (flow) {
                Flow.RUNNING, Flow.DONE -> {
                    drawRoundRect(c.cometTail(0f, fill), size = Size(fill, h), cornerRadius = r)
                    if (flow == Flow.RUNNING) {
                        // The glint running through the tail towards the head.
                        val g = 28.dp.toPx()
                        val gx = -g + (fill + g) * phase
                        drawRoundRect(
                            Brush.horizontalGradient(listOf(Color.Transparent, Color.White.copy(alpha = 0.55f), Color.Transparent), gx, gx + g),
                            size = Size(fill, h),
                            cornerRadius = r,
                        )
                        head(c, Offset(fill - h / 2, h / 2), h)
                    }
                }
                Flow.WAITING -> drawRoundRect(c.textSecondary.copy(alpha = breath * 0.6f), size = Size(fill, h), cornerRadius = r)
                Flow.PAUSED -> drawRoundRect(c.textSecondary.copy(alpha = 0.55f), size = Size(fill, h), cornerRadius = r)
                Flow.ERROR -> drawRoundRect(c.bad, size = Size(fill, h), cornerRadius = r)
            }
        }
    }
}

/** The tail along a bar, ember to amber to the cream head. */
private fun DdmColors.cometTail(from: Float, to: Float) =
    Brush.horizontalGradient(listOf(ember.copy(alpha = 0.35f), ember, amber, head), startX = from, endX = to.coerceAtLeast(from + 1f))

/** The comet's head: a cream point in its own glow. */
private fun DrawScope.head(c: DdmColors, at: Offset, h: Float) {
    drawCircle(Brush.radialGradient(listOf(c.head.copy(alpha = 0.85f), c.amber.copy(alpha = 0.25f), Color.Transparent), at, h * 1.9f), h * 1.9f, at)
    drawCircle(c.head, h * 0.62f, at)
}

/** Draws [block] mirrored in right-to-left languages (a bar fills from the reading start). */
private inline fun DrawScope.mirrored(crossinline block: DrawScope.() -> Unit) {
    if (layoutDirection == LayoutDirection.Rtl) scale(-1f, 1f) { block() } else block()
}

/**
 * One spark around what it decorates, once, when [play] becomes true (a download done, a file
 * arrived, a computer paired): a ring and eight rays in the comet's colours, gone in under a second.
 */
fun Modifier.spark(play: Boolean, color: Color? = null): Modifier = composed {
    val c = Ddm.colors
    val still = reducedMotion()
    val a = remember { Animatable(1f) }
    LaunchedEffect(play) {
        if (play && !still) {
            a.snapTo(0f)
            a.animateTo(1f, tween(900, easing = FastOutSlowInEasing))
        }
    }
    val tint = color ?: c.amber
    drawWithContent {
        drawContent()
        val t = a.value
        if (t <= 0f || t >= 1f) return@drawWithContent
        val center = Offset(size.width / 2, size.height / 2)
        val base = size.minDimension / 2
        drawCircle(tint.copy(alpha = (1f - t) * 0.8f), base * (1f + 0.55f * t), center, style = Stroke(width = 2.dp.toPx() * (1f - t) + 0.5f))
        for (i in 0 until 8) {
            val ang = Math.PI * 2 * i / 8 + Math.PI / 8
            val from = base * (1.05f + 0.45f * t)
            val to = from + base * 0.32f * (1f - t * 0.6f)
            drawLine(
                (if (i % 2 == 0) c.head else tint).copy(alpha = 1f - t),
                Offset(center.x + (cos(ang) * from).toFloat(), center.y + (sin(ang) * from).toFloat()),
                Offset(center.x + (cos(ang) * to).toFloat(), center.y + (sin(ang) * to).toFloat()),
                strokeWidth = 2.5.dp.toPx(),
                cap = StrokeCap.Round,
            )
        }
    }
}

/* ---------------------------------------------------------------- loading: content-shaped skeletons */

/** Where the shimmer is now (one sweep shared by every skeleton on screen). */
@Composable
private fun shimmerPhase(): Float {
    if (reducedMotion()) return 0.5f
    val t = rememberInfiniteTransition(label = "shimmer")
    val v by t.animateFloat(-0.4f, 1.4f, infiniteRepeatable(tween(1_400, easing = LinearEasing)), label = "shimmer-x")
    return v
}

/** A block of a skeleton: the content's shape, with a soft light sweeping over it. */
@Composable
fun Bone(modifier: Modifier, shape: androidx.compose.ui.graphics.Shape = CircleShape) {
    val c = Ddm.colors
    val x = shimmerPhase()
    val shine = if (c.dark) Color.White.copy(alpha = 0.07f) else Color.White.copy(alpha = 0.7f)
    Box(
        modifier.clip(shape).drawBehind {
            drawRect(c.track)
            val w = size.width
            drawRect(Brush.horizontalGradient(listOf(Color.Transparent, shine, Color.Transparent), w * x - w * 0.5f, w * x + w * 0.5f))
        },
    )
}

/** A download row while the list loads: its kind's square, its name, its bar, its line. */
@Composable
fun SkeletonRow(modifier: Modifier = Modifier, bar: Boolean = true) {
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

/** A computer's card while it is asked: its picture, name, state and figures. */
@Composable
fun SkeletonComputer(modifier: Modifier = Modifier) {
    Column(Readable.then(modifier).padding(horizontal = 12.dp, vertical = 6.dp)) {
        Column(
            Modifier.fillMaxWidth().clip(ke.co.kavangi.dannex.ui.theme.CardShape).background(Ddm.colors.card).padding(18.dp),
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
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                repeat(3) { Bone(Modifier.weight(1f).height(44.dp), RoundedCornerShape(14.dp)) }
            }
        }
    }
}

/* ---------------------------------------------------------------- empty states: the night scenes */

/** What an empty screen's scene shows under the comet. */
enum class Scene { PHONE, COMPUTER, PLAY, SEARCH, SEND, DONE }

/**
 * A small night scene for an empty screen or a moment: a round of night sky with its stars, the
 * comet crossing it towards the thing the screen is about. Its stars twinkle (unless the person
 * asked for no animations).
 */
@Composable
fun CometScene(scene: Scene, modifier: Modifier = Modifier, size: Dp = 148.dp) {
    val c = Ddm.colors
    val still = reducedMotion()
    val t = rememberInfiniteTransition(label = "scene")
    val twinkle by if (still) remember { androidx.compose.runtime.mutableFloatStateOf(0.5f) } else {
        t.animateFloat(0f, 1f, infiniteRepeatable(tween(2_800, easing = LinearEasing), RepeatMode.Reverse), label = "twinkle")
    }
    Canvas(modifier.size(size)) {
        val s = this.size.minDimension
        val center = Offset(s / 2, s / 2)
        val r = s * 0.46f
        // The sky.
        drawCircle(Brush.verticalGradient(listOf(c.skyHigh, c.sky), center.y - r, center.y + r), r, center)
        drawCircle(c.onSky.copy(alpha = 0.10f), r, center, style = Stroke(1.dp.toPx()))
        // Its stars.
        val stars = listOf(0.30f to 0.26f, 0.70f to 0.22f, 0.22f to 0.58f, 0.80f to 0.55f, 0.52f to 0.16f, 0.38f to 0.80f, 0.66f to 0.83f)
        stars.forEachIndexed { i, (x, y) ->
            val a = 0.35f + 0.5f * (if (i % 2 == 0) twinkle else 1f - twinkle)
            drawCircle(c.onSky.copy(alpha = a), (if (i % 3 == 0) 2.2f else 1.5f).dp.toPx(), Offset(s * x, s * y))
        }
        // The comet, from the upper start towards the thing below.
        val headAt = Offset(s * 0.60f, s * 0.44f)
        val tail = Path().apply {
            moveTo(s * 0.17f, s * 0.20f)
            quadraticTo(s * 0.36f, s * 0.26f, headAt.x - s * 0.02f, headAt.y - s * 0.035f)
            lineTo(headAt.x + s * 0.02f, headAt.y + s * 0.035f)
            quadraticTo(s * 0.34f, s * 0.36f, s * 0.17f, s * 0.20f)
            close()
        }
        drawPath(tail, Brush.linearGradient(listOf(c.ember.copy(alpha = 0f), c.ember, c.amber), Offset(s * 0.17f, s * 0.20f), headAt))
        drawCircle(Brush.radialGradient(listOf(c.head, c.amber.copy(alpha = 0.35f), Color.Transparent), headAt, s * 0.11f), s * 0.11f, headAt)
        drawCircle(c.head, s * 0.045f, headAt)
        // The thing.
        val ink = c.onSky
        val stroke = Stroke(width = s * 0.026f, cap = StrokeCap.Round)
        val o = Offset(s * 0.56f, s * 0.58f)
        when (scene) {
            Scene.PHONE -> {
                drawRoundRect(ink, Offset(o.x, o.y), Size(s * 0.17f, s * 0.27f), CornerRadius(s * 0.035f), style = stroke)
                arrowDown(ink, Offset(o.x + s * 0.085f, o.y + s * 0.06f), s * 0.12f, stroke.width)
            }
            Scene.COMPUTER, Scene.SEND -> {
                val m = Offset(s * 0.47f, s * 0.60f)
                drawRoundRect(ink, m, Size(s * 0.30f, s * 0.19f), CornerRadius(s * 0.025f), style = stroke)
                drawLine(ink, Offset(m.x + s * 0.15f, m.y + s * 0.19f), Offset(m.x + s * 0.15f, m.y + s * 0.25f), stroke.width, StrokeCap.Round)
                drawLine(ink, Offset(m.x + s * 0.08f, m.y + s * 0.25f), Offset(m.x + s * 0.22f, m.y + s * 0.25f), stroke.width, StrokeCap.Round)
                if (scene == Scene.SEND) arrowDown(ink, Offset(m.x + s * 0.15f, m.y + s * 0.03f), s * 0.11f, stroke.width)
            }
            Scene.PLAY -> {
                val pc = Offset(s * 0.64f, s * 0.68f)
                drawCircle(ink, s * 0.13f, pc, style = stroke)
                drawPath(
                    Path().apply {
                        moveTo(pc.x - s * 0.035f, pc.y - s * 0.06f)
                        lineTo(pc.x + s * 0.065f, pc.y)
                        lineTo(pc.x - s * 0.035f, pc.y + s * 0.06f)
                        close()
                    },
                    ink,
                )
            }
            Scene.SEARCH -> {
                val g = Offset(s * 0.62f, s * 0.66f)
                drawCircle(ink, s * 0.10f, g, style = stroke)
                drawLine(ink, Offset(g.x + s * 0.07f, g.y + s * 0.07f), Offset(g.x + s * 0.15f, g.y + s * 0.15f), stroke.width * 1.3f, StrokeCap.Round)
            }
            Scene.DONE -> {
                val d = Offset(s * 0.64f, s * 0.68f)
                drawCircle(c.good, s * 0.13f, d)
                drawPath(
                    Path().apply {
                        moveTo(d.x - s * 0.06f, d.y)
                        lineTo(d.x - s * 0.015f, d.y + s * 0.045f)
                        lineTo(d.x + s * 0.065f, d.y - s * 0.05f)
                    },
                    c.sky,
                    style = Stroke(width = s * 0.03f, cap = StrokeCap.Round),
                )
            }
        }
    }
}

private fun DrawScope.arrowDown(color: Color, top: Offset, length: Float, width: Float) {
    val bottom = Offset(top.x, top.y + length)
    drawLine(color, top, bottom, width, StrokeCap.Round)
    drawLine(color, bottom, Offset(bottom.x - length * 0.38f, bottom.y - length * 0.38f), width, StrokeCap.Round)
    drawLine(color, bottom, Offset(bottom.x + length * 0.38f, bottom.y - length * 0.38f), width, StrokeCap.Round)
}

/* ---------------------------------------------------------------- a send's stages */

/**
 * A send's way as stops on a line: each stop named under its dot; the ones passed in plum, the
 * one it is at lit (amber while it moves, red when it failed there), the ones ahead quiet.
 * [at]: the index of the stop it is at ([stops].size when every stop is passed).
 */
@Composable
fun StageTrack(stops: List<String>, at: Int, failed: Boolean = false, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    val still = reducedMotion()
    val t = rememberInfiniteTransition(label = "stage")
    val pulse by if (still || failed || at >= stops.size) remember { androidx.compose.runtime.mutableFloatStateOf(1f) } else {
        t.animateFloat(0.55f, 1f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "stage-pulse")
    }
    Row(
        modifier.fillMaxWidth().drawBehind {
            val n = stops.size
            val y = 7.dp.toPx()
            fun cx(i: Int): Float {
                val x = size.width * (i + 0.5f) / n
                return if (layoutDirection == LayoutDirection.Rtl) size.width - x else x
            }
            drawLine(c.track, Offset(cx(0), y), Offset(cx(n - 1), y), 3.dp.toPx(), StrokeCap.Round)
            val reached = at.coerceIn(0, n - 1)
            if (reached > 0) drawLine(c.plum, Offset(cx(0), y), Offset(cx(reached), y), 3.dp.toPx(), StrokeCap.Round)
        },
    ) {
        stops.forEachIndexed { i, label ->
            val passed = i < at
            val here = i == at
            Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                Box(Modifier.size(14.dp), contentAlignment = Alignment.Center) {
                    when {
                        passed -> Box(Modifier.size(12.dp).clip(CircleShape).drawBehind { drawCircle(c.plum) })
                        here -> Box(
                            Modifier.size(14.dp).clip(CircleShape).drawBehind {
                                val col = if (failed) c.bad else c.amber
                                drawCircle(col.copy(alpha = 0.3f * pulse))
                                drawCircle(col, size.minDimension * 0.32f)
                            },
                        )
                        else -> Box(Modifier.size(10.dp).clip(CircleShape).drawBehind { drawCircle(c.card); drawCircle(c.track, style = Stroke(2.dp.toPx())) })
                    }
                }
                Spacer(Modifier.height(4.dp))
                Text(
                    label,
                    style = MaterialTheme.typography.labelSmall,
                    color = when {
                        here && failed -> c.bad
                        here || passed -> c.text
                        else -> c.textSecondary
                    },
                    textAlign = TextAlign.Center,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
