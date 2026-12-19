package ke.co.kavangi.dannex.queues

import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.WhenDone
import ke.co.kavangi.dannex.downloads.Notices

/**
 * Queue [e] is done: what it brought, how many of it failed, and, when it was asked to, that
 * everything else was paused ([stopped] transfers of it). One notification per queue, the last
 * run's.
 */
fun Notices.queueEnded(e: Queues.Ended, stopped: Int) {
    if (!allowed()) return
    val name = e.queue.label(context)
    val res = context.resources
    val brought = if (e.done.files > 0) {
        context.getString(
            R.string.queue_done_brought,
            res.getQuantityString(R.plurals.files_count, e.done.files, e.done.files), fmt.size(e.done.bytes),
        )
    } else {
        null
    }
    val failed = if (e.failed > 0) res.getQuantityString(R.plurals.queue_done_failed, e.failed, e.failed) else null
    val paused = if (e.queue.whenDone == WhenDone.STOP_ALL && stopped > 0) context.getString(R.string.queue_done_stopped_all) else null
    val text = listOfNotNull(brought, failed, paused).joinToString(" · ").ifEmpty { return }
    val number = QUEUE_ID + (e.queue.id % 10_000).toInt()
    nm.notify(
        number,
        NotificationCompat.Builder(context, channel(if (e.failed > 0 && e.done.files == 0) Notices.PROBLEMS else Notices.DONE))
            .setSmallIcon(R.drawable.ic_stat_ddm)
            .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
            .setContentTitle(context.getString(R.string.queue_done_title, name))
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setContentIntent(openApp(request = number))
            .build(),
    )
}

/** The queues' notifications' numbers (from here on by the queue's id; under the downloads'). */
private const val QUEUE_ID = 100
