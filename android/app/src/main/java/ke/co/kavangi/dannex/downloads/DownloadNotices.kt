package ke.co.kavangi.dannex.downloads

import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.ActionsReceiver
import ke.co.kavangi.dannex.core.Units
import ke.co.kavangi.dannex.data.NoticeKind
import java.util.concurrent.ConcurrentHashMap

/**
 * The channels' ids: the base id with Sound and Vibration on (as every version before 2.4 made
 * them), a variant of it otherwise (`done-qv`: quiet, vibrating).
 */
object Channels {
    fun id(base: String, sound: Boolean, vibrate: Boolean): String =
        if (sound && vibrate) base else "$base-${if (sound) "s" else "q"}${if (vibrate) "v" else "n"}"

    /** Every id channel [base] can have. */
    fun variants(base: String): List<String> =
        listOf(true, false).flatMap { s -> listOf(true, false).map { v -> id(base, s, v) } }
}

private val lastPosted = ConcurrentHashMap<Long, Long>()

/**
 * One download's progress in its own notification (Settings → Notifications → Progress): its
 * name, how far, its speed, Pause and Cancel. Quiet, at most once a second; replaced by
 * "Download complete" or why it stopped, under the same number. A video's says what it does
 * besides fetching ([step]); a recording has Stop and keep in Pause's place, as that is what it does.
 */
fun Notices.progress(id: Long, name: String, done: Long, size: Long, speed: Long, from: String?, step: Live.Step? = null, recorded: Long = 0) {
    if (!shows(NoticeKind.PROGRESS)) return
    val now = System.currentTimeMillis()
    if (now - (lastPosted[id] ?: 0) < 1_000) return
    lastPosted[id] = now
    val recording = step == Live.Step.RECORDING
    val text = if (step != null) {
        when (step) {
            Live.Step.LOOKING -> context.getString(R.string.status_looking_up)
            Live.Step.RECORDING -> context.getString(R.string.status_recording, Units.clock(recorded), fmt.size(done))
            Live.Step.JOINING -> context.getString(R.string.status_joining)
        }
    } else if (size > 0) {
        context.getString(R.string.notif_active_text, fmt.size(done), fmt.size(size), fmt.speed(speed))
    } else {
        context.getString(R.string.notif_progress_unknown, fmt.size(done), fmt.speed(speed))
    }
    val n = NotificationCompat.Builder(context, channel(Notices.ACTIVE))
        .setSmallIcon(R.drawable.ic_stat_ddm)
        .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
        .setContentTitle(name)
        .setContentText(text)
        .setSubText(from?.let { context.getString(R.string.from_computer, it) })
        // Pause all and the rules end a recording too: said where Stop and keep is.
        .apply { if (recording) setStyle(NotificationCompat.BigTextStyle().bigText(text + "\n" + context.getString(R.string.recording_ends_note))) }
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .setSilent(true)
        .setGroup(GROUP)
        .setCategory(NotificationCompat.CATEGORY_PROGRESS)
        .apply {
            if (size > 0 && (step == null || done < size)) setProgress(1000, ((done * 1000) / size).toInt().coerceIn(0, 1000), false) else setProgress(0, 0, true)
        }
        .addAction(0, context.getString(if (recording) R.string.action_stop_recording else R.string.action_pause), ActionsReceiver.intent(context, ActionsReceiver.PAUSE, id, Notices.notificationId(id) + 4))
        .addAction(0, context.getString(R.string.action_cancel), ActionsReceiver.intent(context, ActionsReceiver.CANCEL, id, Notices.notificationId(id) + 5))
        .setContentIntent(openApp(id = id, request = Notices.notificationId(id)))
        .build()
    progressShown += id
    nm.notify(Notices.notificationId(id), n)
}

/** A download's progress notification gone (it paused, or waits). */
fun Notices.cancelProgress(id: Long) {
    lastPosted.remove(id)
    if (progressShown.remove(id)) nm.cancel(Notices.notificationId(id))
}

/** Paused from its notification: it stays there with Resume and Cancel. */
fun Notices.paused(id: Long, name: String) {
    if (!shows(NoticeKind.PROGRESS)) return
    val n = NotificationCompat.Builder(context, channel(Notices.ACTIVE))
        .setSmallIcon(R.drawable.ic_stat_ddm)
        .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
        .setContentTitle(name)
        .setContentText(context.getString(R.string.status_paused))
        .setSilent(true)
        .setGroup(GROUP)
        .setAutoCancel(true)
        .addAction(0, context.getString(R.string.action_resume), ActionsReceiver.intent(context, ActionsReceiver.RESUME, id, Notices.notificationId(id) + 4))
        .addAction(0, context.getString(R.string.action_cancel), ActionsReceiver.intent(context, ActionsReceiver.CANCEL, id, Notices.notificationId(id) + 5))
        .setContentIntent(openApp(id = id, request = Notices.notificationId(id)))
        .build()
    nm.notify(Notices.notificationId(id), n)
}

/** A computer sent a file that waits for Save (Settings → Computers): Save, or Skip. */
fun Notices.askToSave(id: Long, name: String, from: String, size: Long?) {
    if (!shows(NoticeKind.RECEIVED)) return
    val n = NotificationCompat.Builder(context, channel(Notices.SENT))
        .setSmallIcon(R.drawable.ic_stat_ddm)
        .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
        .setContentTitle(context.getString(R.string.notif_sent_ask, from))
        .setContentText(if (size != null && size > 0) "$name · ${fmt.size(size)}" else name)
        .setAutoCancel(true)
        .setCategory(NotificationCompat.CATEGORY_STATUS)
        .addAction(0, context.getString(R.string.action_save), ActionsReceiver.intent(context, ActionsReceiver.SAVE, id, Notices.notificationId(id) + 4))
        .addAction(0, context.getString(R.string.action_skip), ActionsReceiver.intent(context, ActionsReceiver.CANCEL, id, Notices.notificationId(id) + 5))
        .setContentIntent(openApp(id = id, request = Notices.notificationId(id)))
        .build()
    nm.notify(Notices.notificationId(id), n)
}

private const val GROUP = "ddm-downloads"
