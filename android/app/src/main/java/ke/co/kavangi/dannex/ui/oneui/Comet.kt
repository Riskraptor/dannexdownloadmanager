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
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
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
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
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
                // Its size unknown: a comet crossing the bar, coming in at its start and going out at
                // its end (held to the bar's length; its glow keeps its height).
                val w = size.width * 0.38f
                val x = -w + (size.width + w) * phase
                clipRect(0f, -h * 4, size.width, h * 5) {
                    drawRoundRect(c.cometTail(x, x + w), topLeft = Offset(x, 0f), size = Size(w, h), cornerRadius = r)
                    cometHead(c, Offset(x + w - h / 2, h / 2), h)
                }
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
                        cometHead(c, Offset(fill - h / 2, h / 2), h)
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
internal fun DrawScope.cometHead(c: DdmColors, at: Offset, h: Float) {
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

/* ---------------------------------------------------------------- empty states: the night scenes */

/** What an empty screen's scene shows under the comet. */
enum class Scene { PHONE, COMPUTER, PLAY, SEARCH, SEND, DONE, OFFLINE }

/**
 * A small night scene for an empty screen or a moment: a round of night sky with its stars, the
 * comet crossing it towards the thing the screen is about. Its stars twinkle (unless the person
 * asked for no animations). [waiting]: something is being waited for there (a computer asked, a
 * torrent looked up): the thing sits in the middle and the comet goes round it, passing behind
 * it and in front of it, on a tilted ring.
 */
@Composable
fun CometScene(scene: Scene, modifier: Modifier = Modifier, size: Dp = 148.dp, waiting: Boolean = false) {
    val c = Ddm.colors
    val still = reducedMotion()
    val t = rememberInfiniteTransition(label = "scene")
    val twinkle by if (still) remember { androidx.compose.runtime.mutableFloatStateOf(0.5f) } else {
        t.animateFloat(0f, 1f, infiniteRepeatable(tween(2_800, easing = LinearEasing), RepeatMode.Reverse), label = "twinkle")
    }
    val orbit by if (still || !waiting) remember { androidx.compose.runtime.mutableFloatStateOf(0.12f) } else {
        t.animateFloat(0f, 1f, infiniteRepeatable(tween(2_600, easing = LinearEasing)), label = "orbit")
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
        if (!waiting) {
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
            thing(scene, s, c)
            return@Canvas
        }
        // The thing in the middle, the comet round it: behind it on the far half of its ring.
        val angle = orbit * 2f * Math.PI.toFloat()
        val near = sin(angle) > 0f
        if (!near) orbiting(c, s, angle)
        val (fx, fy) = thingCentre(scene)
        translate(s * (0.5f - fx), s * (0.5f - fy)) { thing(scene, s, c) }
        if (near) orbiting(c, s, angle)
    }
}

/** Where the comet is on its ring at [angle]: an ellipse round the scene's middle, tilted up to the end. */
private fun ringAt(s: Float, angle: Float): Offset {
    val x = s * 0.35f * cos(angle)
    val y = s * 0.12f * sin(angle)
    val tilt = -0.28f
    return Offset(s / 2 + x * cos(tilt) - y * sin(tilt), s / 2 + x * sin(tilt) + y * cos(tilt))
}

/** The comet going round: its tail along the ring behind it, thinning; bigger on the near half. */
private fun DrawScope.orbiting(c: DdmColors, s: Float, angle: Float) {
    val depth = 0.78f + 0.22f * sin(angle)
    val parts = 18
    val step = 0.09f
    for (k in parts - 1 downTo 0) {
        val f = k / parts.toFloat()
        val tint = androidx.compose.ui.graphics.lerp(c.amber, c.ember, f).copy(alpha = (1f - f) * 0.95f)
        drawLine(tint, ringAt(s, angle - k * step), ringAt(s, angle - (k + 1) * step), s * 0.034f * (1f - f * 0.8f) * depth, StrokeCap.Round)
    }
    val headAt = ringAt(s, angle)
    drawCircle(Brush.radialGradient(listOf(c.head, c.amber.copy(alpha = 0.35f), Color.Transparent), headAt, s * 0.10f * depth), s * 0.10f * depth, headAt)
    drawCircle(c.head, s * 0.042f * depth, headAt)
}

/** The middle of the thing [scene] draws, as fractions of the scene. */
private fun thingCentre(scene: Scene): Pair<Float, Float> = when (scene) {
    Scene.PHONE -> 0.645f to 0.715f
    Scene.COMPUTER, Scene.SEND -> 0.62f to 0.725f
    Scene.PLAY, Scene.DONE -> 0.64f to 0.68f
    Scene.SEARCH -> 0.645f to 0.685f
    Scene.OFFLINE -> 0.64f to 0.69f
}

/** The thing the screen is about, in the scene's lower end. */
private fun DrawScope.thing(scene: Scene, s: Float, c: DdmColors) {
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
        // The waves of a connection, struck through.
        Scene.OFFLINE -> {
            val p = Offset(s * 0.64f, s * 0.78f)
            drawCircle(ink, s * 0.02f, p)
            for (w in listOf(0.085f, 0.165f)) drawArc(ink, 225f, 90f, false, Offset(p.x - s * w, p.y - s * w), Size(s * w * 2, s * w * 2), style = stroke)
            val from = Offset(p.x - s * 0.10f, p.y - s * 0.19f)
            val to = Offset(p.x + s * 0.10f, p.y + s * 0.02f)
            drawLine(c.sky, from, to, stroke.width * 3f, StrokeCap.Round)
            drawLine(ink, from, to, stroke.width, StrokeCap.Round)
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
    // The line passed grows to the next stop when one is reached (never jumps there).
    val reached by animateFloatAsState(at.coerceIn(0, stops.size - 1).toFloat(), tween(650, easing = FastOutSlowInEasing), label = "stage-reached")
    Row(
        modifier.fillMaxWidth().drawBehind {
            val n = stops.size
            val y = 7.dp.toPx()
            fun cx(i: Float): Float {
                val x = size.width * (i + 0.5f) / n
                return if (layoutDirection == LayoutDirection.Rtl) size.width - x else x
            }
            drawLine(c.track, Offset(cx(0f), y), Offset(cx(n - 1f), y), 3.dp.toPx(), StrokeCap.Round)
            if (reached > 0f) drawLine(c.plum, Offset(cx(0f), y), Offset(cx(reached), y), 3.dp.toPx(), StrokeCap.Round)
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
