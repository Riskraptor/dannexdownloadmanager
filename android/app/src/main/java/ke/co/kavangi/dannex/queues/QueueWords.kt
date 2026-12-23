package ke.co.kavangi.dannex.queues

import android.content.Context
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.QueueEntity

/*
 * A queue in words: the same ones on its card, in the Now panel, in the notification and on the
 * home screen's widget.
 */

/** A queue's name as the person reads it: the main one has the app's word for it until it is renamed. */
fun QueueEntity.label(context: Context): String = name.ifBlank { context.getString(R.string.queue_main) }

/** A start less than a day away needs its hour only; a later one its day too. */
private const val DAY_MS = 24 * 3_600_000L

/** "Starts at 01:00", "Starts on Monday at 01:00". */
fun startsText(context: Context, fmt: Formats, at: Long, now: Long): String =
    if (at - now < DAY_MS) context.getString(R.string.queue_starts_at, fmt.hour(at))
    else context.getString(R.string.queue_starts_on, fmt.weekday(at), fmt.hour(at))

/** "Night starts at 01:00", "Night starts on Monday at 01:00". */
fun NextUp.words(context: Context, fmt: Formats, now: Long = System.currentTimeMillis()): String =
    if (at - now < DAY_MS) context.getString(R.string.queue_next_at, queue.label(context), fmt.hour(at))
    else context.getString(R.string.queue_next_on, queue.label(context), fmt.weekday(at), fmt.hour(at))

/** Where a queue stands: "Runs until 07:00", "Starts at 01:00", "Stopped · Starts at 01:00". */
fun Standing.words(context: Context, fmt: Formats, timed: Boolean, now: Long = System.currentTimeMillis()): String = when (this) {
    is Standing.Open -> when {
        early -> context.getString(R.string.queue_started_now)
        until != null -> context.getString(R.string.queue_runs_until, fmt.hour(until))
        timed -> context.getString(R.string.queue_runs_out)
        else -> context.getString(R.string.queue_always)
    }
    is Standing.Closed -> opens?.let { startsText(context, fmt, it, now) } ?: context.getString(R.string.queue_stopped)
    is Standing.Stopped -> listOfNotNull(
        context.getString(R.string.queue_stopped), opens?.let { startsText(context, fmt, it, now) },
    ).joinToString(" · ")
}
