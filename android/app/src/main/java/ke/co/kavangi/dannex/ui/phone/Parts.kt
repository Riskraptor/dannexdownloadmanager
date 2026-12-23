package ke.co.kavangi.dannex.ui.phone

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.downloads.Segment
import ke.co.kavangi.dannex.ui.oneui.reducedMotion
import ke.co.kavangi.dannex.ui.theme.Ddm

/** One stretch of a file on its bar, as fractions of it: what is here of it, and whether a connection works at its end. */
data class Stretch(val from: Float, val to: Float, val working: Boolean)

/**
 * [parts] of a file of [size] bytes as the bar shows them: each part's bytes from where it
 * starts; parts that touch (one done, the next begun) as one stretch, so a file that came over
 * a hundred small parts isn't drawn as a hundred.
 */
fun stretches(parts: List<Segment>, size: Long): List<Stretch> {
    if (size <= 0) return emptyList()
    val out = ArrayList<Stretch>()
    for (p in parts.sortedBy { it.start }) {
        if (p.done <= 0 && p.complete) continue
        val s = Stretch(p.start.toFloat() / size, ((p.start + p.done).toFloat() / size).coerceAtMost(1f), working = !p.complete)
        val last = out.lastOrNull()
        if (last != null && !last.working && s.from - last.to < 0.0005f) {
            out[out.lastIndex] = Stretch(last.from, s.to, s.working)
        } else {
            out += s
        }
    }
    return out
}

/**
 * A file as its connections fill it: one bar, each connection's stretch growing from where it
 * began with the comet's head at its end, breathing while it runs ([running]; still with reduced
 * motion). Mirrored in right-to-left languages.
 */
@Composable
fun ConnectionsBar(parts: List<Segment>, size: Long, running: Boolean, label: String, modifier: Modifier = Modifier, height: Dp = 22.dp) {
    val c = Ddm.colors
    val still = reducedMotion() || !running
    val t = rememberInfiniteTransition(label = "connections")
    val breath by if (still) remember { mutableFloatStateOf(1f) } else {
        t.animateFloat(0.45f, 1f, infiniteRepeatable(tween(900, easing = LinearEasing), RepeatMode.Reverse), label = "breath")
    }
    val drawn = stretches(parts, size)
    val whole = if (size > 0) (parts.sumOf { it.done }.toFloat() / size).coerceIn(0f, 1f) else 0f
    Canvas(
        modifier.fillMaxWidth().height(height).semantics {
            contentDescription = label
            progressBarRangeInfo = ProgressBarRangeInfo(whole, 0f..1f)
        },
    ) {
        mirror {
            val h = this.size.height
            val w = this.size.width
            val r = CornerRadius(h * 0.32f, h * 0.32f)
            drawRoundRect(c.onSky.copy(alpha = 0.14f), cornerRadius = r)
            clipPath(Path().apply { addRoundRect(RoundRect(0f, 0f, w, h, r)) }) {
                for (s in drawn) {
                    val from = w * s.from
                    val to = w * s.to
                    drawRect(if (running) c.amber else c.onSkySecondary.copy(alpha = 0.7f), Offset(from, 0f), Size((to - from).coerceAtLeast(0f), h))
                    if (s.working) {
                        // Where a connection writes now: the comet's head, as a light at the stretch's end.
                        val tip = 4.dp.toPx()
                        if (running) drawRect(c.head.copy(alpha = 0.25f * breath), Offset(to - tip * 2, 0f), Size(tip * 4, h))
                        drawRect(c.head.copy(alpha = if (running) breath else 0.7f), Offset((to - tip / 2).coerceAtLeast(0f), 0f), Size(tip, h))
                    }
                }
            }
        }
    }
}

/** The top of the speed line's scale for [values]: its fastest moment, with a little air above it. */
internal fun speedTop(values: List<Long>): Float = ((values.maxOrNull() ?: 0L) * 1.15f).coerceAtLeast(1f)

/**
 * The last minute's speed as a line, now at the reading end: [room] places, filled from the end,
 * so a download just begun draws a short line there.
 */
@Composable
fun SpeedLineChart(values: List<Long>, room: Int, label: String, modifier: Modifier = Modifier, height: Dp = 56.dp) {
    val c = Ddm.colors
    Canvas(modifier.fillMaxWidth().height(height).semantics { contentDescription = label }) {
        mirror {
            val w = size.width
            val h = size.height
            drawLine(c.onSky.copy(alpha = 0.18f), Offset(0f, h - 0.5f), Offset(w, h - 0.5f), 1f)
            if (values.size < 2) return@mirror
            val top = speedTop(values)
            val step = w / (room - 1).coerceAtLeast(1)
            fun at(i: Int) = Offset(w - (values.lastIndex - i) * step, h - h * (values[i] / top))
            val line = Path().apply {
                moveTo(at(0).x, at(0).y)
                for (i in 1..values.lastIndex) lineTo(at(i).x, at(i).y)
            }
            val area = Path().apply {
                addPath(line)
                lineTo(w, h)
                lineTo(at(0).x, h)
                close()
            }
            drawPath(area, c.amber.copy(alpha = 0.18f))
            drawPath(line, c.amber, style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
            drawCircle(c.head, 3.5.dp.toPx(), at(values.lastIndex).let { Offset(it.x - 3.5.dp.toPx(), it.y.coerceIn(3.5.dp.toPx(), h)) })
        }
    }
}

private inline fun DrawScope.mirror(crossinline block: DrawScope.() -> Unit) {
    if (layoutDirection == LayoutDirection.Rtl) scale(-1f, 1f) { block() } else block()
}
