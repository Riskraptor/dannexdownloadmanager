package ke.co.kavangi.dannex.ui.queues

import android.os.Build
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.Days
import ke.co.kavangi.dannex.data.QueueEntity
import ke.co.kavangi.dannex.data.QueueNetwork
import ke.co.kavangi.dannex.ui.settings.daysText
import ke.co.kavangi.dannex.ui.settings.phoneLocale
import ke.co.kavangi.dannex.ui.settings.weekOrder
import ke.co.kavangi.dannex.ui.theme.Ddm
import java.text.DateFormatSymbols
import java.util.Calendar
import java.util.Locale

/**
 * The days' shortest names, Monday first: a letter or two, as a calendar's head has them. Where
 * the language's short names are whole words (Arabic), their own letters, not a cut word: those
 * would all begin alike.
 */
internal fun dayLetters(locale: Locale): List<String> = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
    java.time.DayOfWeek.entries.map { it.getDisplayName(java.time.format.TextStyle.NARROW_STANDALONE, locale) }
} else {
    // Before Android 8 only whole short names are at hand.
    val short = DateFormatSymbols.getInstance(locale).shortWeekdays
    (0 until 7).map { iso -> short[(iso + 1) % 7 + 1].take(2) }
}

/** The days a queue starts on as a row of small circles, the chosen ones filled. */
@Composable
internal fun DayDots(days: Int, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    val locale = phoneLocale()
    val order = remember(locale) { weekOrder(Calendar.getInstance(locale).firstDayOfWeek) }
    val letters = remember(locale) { dayLetters(locale) }
    val said = daysText(days)
    Row(modifier.clearAndSetSemantics { contentDescription = said }, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        order.forEach { iso ->
            val on = Days.has(days, iso)
            Box(Modifier.size(26.dp).clip(CircleShape).background(if (on) c.accentSoft else Color.Transparent), contentAlignment = Alignment.Center) {
                Text(letters[iso], style = MaterialTheme.typography.labelMedium, color = if (on) c.accent else c.textSecondary.copy(alpha = 0.6f), maxLines = 1)
            }
        }
    }
}

/** A day's stretches from [start] to [stop] (minutes; null: no end), as shares of the day: two when it runs past midnight. */
internal fun dayParts(start: Int, stop: Int?): List<Pair<Float, Float>> {
    val day = 24 * 60f
    return when {
        stop == null -> listOf(start / day to 1f)
        stop == start -> listOf(0f to 1f)
        stop > start -> listOf(start / day to stop / day)
        else -> listOf(0f to stop / day, start / day to 1f)
    }
}

/** The day as a line, midnight to midnight: a queue's hours lit on it, and where the day is now. On the night band. */
@Composable
internal fun DayLine(q: QueueEntity, nowMinute: Int, modifier: Modifier = Modifier) {
    val c = Ddm.colors
    val parts = dayParts(q.startMinute, if (q.stops) q.stopMinute else null)
    Canvas(modifier.fillMaxWidth().height(22.dp).clearAndSetSemantics {}) {
        val rtl = layoutDirection == LayoutDirection.Rtl
        val thick = 8.dp.toPx()
        val y = size.height / 2
        fun x(share: Float) = size.width * if (rtl) 1f - share else share
        fun stretch(a: Float, b: Float, color: Color) {
            val from = minOf(x(a), x(b))
            drawRoundRect(color, Offset(from, y - thick / 2), Size(maxOf(kotlin.math.abs(x(b) - x(a)), thick), thick), CornerRadius(thick / 2))
        }
        stretch(0f, 1f, c.onSky.copy(alpha = 0.14f))
        for ((a, b) in parts) stretch(a, b, c.head.copy(alpha = 0.78f))
        // Six, noon and eighteen: enough to read the hours by.
        for (i in 1..3) drawCircle(c.onSky.copy(alpha = 0.35f), 1.2.dp.toPx(), Offset(x(i / 4f), y + thick / 2 + 4.dp.toPx()))
        val now = x(nowMinute / (24 * 60f)).coerceIn(5.dp.toPx(), size.width - 5.dp.toPx())
        drawCircle(c.onSky, 5.dp.toPx(), Offset(now, y))
        drawCircle(c.amber, 3.5.dp.toPx(), Offset(now, y))
    }
}

/** "4 files · 2.3 GB", or that nothing waits in it. */
@Composable
internal fun queueLoad(v: QueueView, fmt: Formats): String = if (v.items.isEmpty()) stringResource(R.string.queue_empty) else listOfNotNull(
    pluralStringResource(R.plurals.files_count, v.items.size, v.items.size),
    if (v.left > 0) fmt.size(v.left) else null,
).joinToString(" · ")

/** The hours: "01:00 – 07:00", or "from 01:00" for one that runs until its list is done. */
@Composable
internal fun queueHours(q: QueueEntity, fmt: Formats): String =
    if (q.stops) stringResource(R.string.schedule_window, fmt.timeOfDay(q.startMinute), fmt.timeOfDay(q.stopMinute))
    else stringResource(R.string.queue_hours_from, fmt.timeOfDay(q.startMinute))

/** What sets it apart from the other downloads: "2 at once · 1 MB/s · Wi-Fi only"; null: nothing. */
@Composable
internal fun queueTerms(q: QueueEntity, fmt: Formats): String? = listOfNotNull(
    if (q.atOnce > 0) pluralStringResource(R.plurals.queue_at_once, q.atOnce, q.atOnce) else null,
    if (q.limitKbps > 0) stringResource(R.string.queue_up_to, fmt.speed(q.limitKbps * 1024L)) else null,
    when (q.network) {
        QueueNetwork.SETTINGS -> null
        QueueNetwork.WIFI -> stringResource(R.string.queue_network_wifi)
        QueueNetwork.ANY -> stringResource(R.string.queue_network_any)
    },
    if (q.charging) stringResource(R.string.queue_charging_short) else null,
).joinToString(" · ").ifEmpty { null }
