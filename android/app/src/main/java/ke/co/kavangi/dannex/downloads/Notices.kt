package ke.co.kavangi.dannex.downloads

import android.Manifest
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.net.toUri
import ke.co.kavangi.dannex.MainActivity
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.ActionsReceiver
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.data.DoneActions
import ke.co.kavangi.dannex.data.NoticeKind
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.naming.MediaKinds

/**
 * DDM's notifications. Each opens the app (never another app's screen), at the download it is
 * about; an app sent by a computer also offers Install, which opens Android's own installer.
 */
class Notices(internal val context: Context, private val settings: () -> Settings = { Settings() }) {

    internal val nm = context.getSystemService(NotificationManager::class.java)
    internal val fmt = Formats(context)

    /**
     * The notification channels (Android 8 and later; older ones have none and need none). A
     * channel's sound and vibration can't change once made, so Settings → Notifications' Sound
     * and Vibration make the channels again under ids of their own ([channel]), the old ones gone.
     */
    fun createChannels() {
        val s = settings()
        val m = NotificationManagerCompat.from(context)
        fun ch(base: String, name: Int, desc: Int, importance: Int) =
            NotificationChannelCompat.Builder(Channels.id(base, s.notifySound, s.notifyVibrate), importance)
                .setName(context.getString(name))
                .setDescription(context.getString(desc))
                .setShowBadge(importance > NotificationManagerCompat.IMPORTANCE_LOW)
                .apply {
                    if (base != ACTIVE) {
                        if (!s.notifySound) setSound(null, null)
                        setVibrationEnabled(s.notifyVibrate)
                    }
                }
                .build()
        m.createNotificationChannelsCompat(
            listOf(
                ch(ACTIVE, R.string.channel_active, R.string.channel_active_desc, NotificationManagerCompat.IMPORTANCE_LOW),
                ch(DONE, R.string.channel_done, R.string.channel_done_desc, NotificationManagerCompat.IMPORTANCE_DEFAULT),
                ch(SENT, R.string.channel_sent, R.string.channel_sent_desc, NotificationManagerCompat.IMPORTANCE_HIGH),
                ch(PROBLEMS, R.string.channel_problems, R.string.channel_problems_desc, NotificationManagerCompat.IMPORTANCE_DEFAULT),
            ),
        )
        // The other variants of each channel (made under another Sound or Vibration) go.
        val now = listOf(DONE, SENT, PROBLEMS).map { channel(it) }.toSet()
        for (base in listOf(DONE, SENT, PROBLEMS)) for (v in Channels.variants(base)) if (v !in now) m.deleteNotificationChannel(v)
    }

    /** The id of channel [base] as Settings' Sound and Vibration have it now. */
    fun channel(base: String): String = if (base == ACTIVE) ACTIVE else settings().let { Channels.id(base, it.notifySound, it.notifyVibrate) }

    /** Whether notifications of [kind] are shown: allowed by Android and by Settings. */
    fun shows(kind: NoticeKind): Boolean = allowed() && settings().notifies(kind)

    fun allowed(): Boolean =
        android.os.Build.VERSION.SDK_INT < 33 ||
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    /** Open the app at the Phone tab, on download [id] (or torrent [torrent]). */
    fun openApp(id: Long? = null, torrent: String? = null, request: Int = 0): PendingIntent =
        PendingIntent.getActivity(
            context,
            request,
            Intent(context, MainActivity::class.java).apply {
                action = MainActivity.ACTION_SHOW
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
                id?.let { putExtra(MainActivity.EXTRA_DOWNLOAD, it) }
                torrent?.let { putExtra(MainActivity.EXTRA_TORRENT, it) }
            },
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    /**
     * What runs now, for the transfers' foreground service: counts, speed and progress; or what
     * they wait for ([waiting]) while nothing runs; and the queue whose hour is next ([next]).
     */
    fun active(files: Int, torrents: Int, speed: Long, done: Long, size: Long, waiting: Set<Hold> = emptySet(), next: String? = null): Notification {
        val idle = files + torrents == 0 || waiting.isNotEmpty()
        val title = when {
            waiting.isNotEmpty() -> context.getString(waiting.min().words)
            files > 0 && torrents > 0 -> context.getString(
                R.string.notif_active_both,
                context.resources.getQuantityString(R.plurals.files_count, files, files),
                context.resources.getQuantityString(R.plurals.torrents_count, torrents, torrents),
            )
            torrents > 0 -> context.resources.getQuantityString(R.plurals.notif_active_torrents, torrents, torrents)
            files > 0 -> context.resources.getQuantityString(R.plurals.notif_active_files, files, files)
            else -> context.getString(R.string.notif_active_idle)
        }
        val text = if (idle) {
            null
        } else if (size > 0) {
            context.getString(R.string.notif_active_text, fmt.size(done), fmt.size(size), fmt.speed(speed))
        } else {
            fmt.speed(speed)
        }
        return NotificationCompat.Builder(context, ACTIVE)
            .setSmallIcon(R.drawable.ic_stat_ddm)
            .setContentTitle(title)
            .setContentText(text)
            .setSubText(next)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
            .apply {
                if (size > 0 && !idle) setProgress(1000, ((done * 1000) / size).toInt().coerceIn(0, 1000), false)
                else if (!idle) setProgress(0, 0, true)
                if (files + torrents > 0) {
                    addAction(0, context.getString(R.string.action_pause_all_short), ActionsReceiver.intent(context, ActionsReceiver.PAUSE_ALL, request = 2))
                }
            }
            .setContentIntent(openApp(request = 1))
            .build()
    }

    /**
     * Transfers run without their service (Android doesn't let it start behind other apps, or its
     * day's time is used up): as fast, but Android may pause them now and then, so it is said, once
     * and quietly, with the way out. Gone when the app is opened ([cancelBehind]).
     */
    fun behind() {
        if (!allowed()) return
        val text = context.getString(R.string.notif_behind_text)
        nm.notify(
            BEHIND_ID,
            NotificationCompat.Builder(context, ACTIVE)
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.notif_behind))
                .setContentText(text)
                .setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setSilent(true)
                .setOnlyAlertOnce(true)
                .setAutoCancel(true)
                .setContentIntent(openApp(request = BEHIND_ID))
                .build(),
        )
    }

    fun cancelBehind() = nm.cancel(BEHIND_ID)

    /** The transfers' notification as things are now ([active]), its service being in front. */
    fun showActive(n: Notification) = nm.notify(ACTIVE_ID, n)

    fun cancelActive() = nm.cancel(ACTIVE_ID)

    /**
     * A download complete: tap opens DDM at it; Open (an app: Install) and Share as Settings →
     * Notifications says; [savedIn] the folder it is in.
     */
    fun done(id: Long, name: String, from: String?, uri: Uri?, savedIn: String? = null) {
        progressShown -= id
        if (!shows(if (from != null) NoticeKind.RECEIVED else NoticeKind.DONE)) {
            nm.cancel(notificationId(id))
            return
        }
        val actions = settings().doneActions
        val apk = MediaKinds.isApk(name)
        // As Sound and Vibration have the channel now (the base id is gone while either is off).
        val b = NotificationCompat.Builder(context, channel(if (from != null) SENT else DONE))
            .setSmallIcon(R.drawable.ic_stat_ddm)
            .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
            .setContentTitle(
                if (from != null) context.getString(R.string.notif_sent_done, from) else context.getString(R.string.notif_done),
            )
            .setContentText(name)
            .setSubText(savedIn?.let { context.getString(R.string.saved_in_folder, it) })
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setContentIntent(openApp(id = id, request = notificationId(id)))
        if (uri != null && actions != DoneActions.NONE) {
            // Opens the file in the app Android picks for its type; an app offers to install.
            val view = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, MediaKinds.mimeOf(name))
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            b.addAction(
                0,
                context.getString(if (apk) R.string.action_install else R.string.action_open),
                PendingIntent.getActivity(context, notificationId(id) + 1, view, PendingIntent.FLAG_IMMUTABLE),
            )
            if (actions == DoneActions.OPEN_SHARE) {
                val send = Intent(Intent.ACTION_SEND).apply {
                    type = MediaKinds.mimeOf(name)
                    putExtra(Intent.EXTRA_STREAM, uri)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                val chooser = Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
                b.addAction(0, context.getString(R.string.action_share), PendingIntent.getActivity(context, notificationId(id) + 3, chooser, PendingIntent.FLAG_IMMUTABLE))
            }
        }
        nm.notify(notificationId(id), b.build())
    }

    /** A computer sent a file: shown at once, before it is saved. */
    fun receiving(id: Long, name: String, from: String) {
        if (!shows(NoticeKind.RECEIVED)) return
        nm.notify(
            notificationId(id),
            NotificationCompat.Builder(context, channel(SENT))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.notif_sent_receiving, from))
                .setContentText(name)
                .setOnlyAlertOnce(true)
                .setAutoCancel(true)
                .setContentIntent(openApp(id = id, request = notificationId(id)))
                .build(),
        )
    }

    fun failed(id: Long, name: String, why: String, retry: Boolean = true) {
        progressShown -= id
        if (!shows(NoticeKind.FAILED)) {
            nm.cancel(notificationId(id))
            return
        }
        nm.notify(
            notificationId(id),
            NotificationCompat.Builder(context, channel(PROBLEMS))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.notif_failed, name))
                .setContentText(why)
                .setStyle(NotificationCompat.BigTextStyle().bigText(why))
                .setAutoCancel(true)
                .apply { if (retry) addAction(0, context.getString(R.string.action_try_again), ActionsReceiver.intent(context, ActionsReceiver.RETRY, id, notificationId(id) + 2)) }
                .setContentIntent(openApp(id = id, request = notificationId(id)))
                .build(),
        )
    }

    /** An update is fetched and Android asks one tap to install it ([ask]: its question). */
    fun updateReady(version: String, ask: Intent) {
        if (!allowed()) return
        nm.notify(
            UPDATE_ID,
            NotificationCompat.Builder(context, channel(DONE))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.notif_update_ready, version))
                .setContentText(context.getString(R.string.notif_update_ready_text))
                .setAutoCancel(true)
                .setContentIntent(
                    PendingIntent.getActivity(context, UPDATE_ID, ask, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT),
                )
                .build(),
        )
    }

    /** The app was just updated to [version]; its downloads go on by themselves. */
    fun updated(version: String) {
        if (!allowed()) return
        nm.notify(
            UPDATE_ID,
            NotificationCompat.Builder(context, channel(DONE))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.notif_updated, version))
                .setContentText(context.getString(R.string.notif_updated_text))
                .setAutoCancel(true)
                .setContentIntent(openApp(request = UPDATE_ID))
                .build(),
        )
    }

    /** A file began to go to a computer: one quiet notification, replaced by [uploaded]'s when it lands. */
    fun uploading(id: Long, name: String, to: String) {
        if (!allowed()) return
        nm.notify(
            uploadId(id),
            NotificationCompat.Builder(context, channel(DONE))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.notif_uploading, to))
                .setContentText(name)
                .setSilent(true)
                .setOnlyAlertOnce(true)
                .setAutoCancel(true)
                .setCategory(NotificationCompat.CATEGORY_PROGRESS)
                .setContentIntent(openSend(request = 4))
                .build(),
        )
    }

    /**
     * A file sent to a computer stopped for its person there: asked whether to take it (quiet),
     * they said no, or it didn't arrive whole twice (in the place of its "Sending to …").
     */
    fun uploadStopped(id: Long, name: String, to: String, failure: ke.co.kavangi.dannex.remote.Failure) {
        if (!allowed()) return
        val title = when (failure) {
            ke.co.kavangi.dannex.remote.Failure.WAITING_FOR_OK -> context.getString(R.string.send_waiting_ok, to)
            ke.co.kavangi.dannex.remote.Failure.SAID_NO -> context.getString(R.string.notif_upload_said_no, to)
            else -> context.getString(R.string.notif_upload_damaged, to)
        }
        nm.notify(
            uploadId(id),
            NotificationCompat.Builder(context, channel(DONE))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(title)
                .setContentText(name)
                .setSilent(failure == ke.co.kavangi.dannex.remote.Failure.WAITING_FOR_OK)
                .setAutoCancel(true)
                .setContentIntent(openSend(request = 5))
                .build(),
        )
    }

    /** Open the app at its Send screen (the outbox). */
    private fun openSend(request: Int): PendingIntent =
        PendingIntent.getActivity(
            context,
            request,
            Intent(context, MainActivity::class.java).apply {
                action = MainActivity.ACTION_SEND_FILES
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
            },
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    private fun uploadId(id: Long) = 900_000 + (id % 90_000).toInt()

    /** A file sent to a computer arrived there (in the place of its "Sending to …"). */
    fun uploaded(id: Long, name: String, to: String, savedIn: String? = null) {
        if (!allowed()) return
        nm.notify(
            uploadId(id),
            NotificationCompat.Builder(context, channel(DONE))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.sent_computer, to))
                .setContentText(if (savedIn != null) context.getString(R.string.saved_on_in, to, ke.co.kavangi.dannex.ui.transfer.folderOf(savedIn)) else name)
                .setSubText(if (savedIn != null) name else null)
                .setAutoCancel(true)
                .setContentIntent(openSend(request = 3))
                .build(),
        )
    }

    fun torrentDone(hash: String, name: String) {
        if (!shows(NoticeKind.DONE)) return
        nm.notify(
            hash.hashCode(),
            NotificationCompat.Builder(context, channel(DONE))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(R.string.notif_done))
                .setContentText(name)
                .setAutoCancel(true)
                .setContentIntent(openApp(torrent = hash, request = hash.hashCode()))
                .build(),
        )
    }

    /**
     * What a computer found in a post shared to it (or what came of a torrent), once known and no
     * screen shows it: found, it opens that computer's list; nothing to save or not read, why, with
     * Try again (sent to the same computer at once; not for a .torrent file, which isn't kept) and
     * Open post. One notification per post: a try again replaces it.
     */
    fun postLooked(f: ke.co.kavangi.dannex.remote.PostLooks.Followed) {
        if (!allowed()) return
        val res = context.resources
        val texts = ke.co.kavangi.dannex.share.PostTexts
        val found = texts.found(f.answer)
        val id = postId(f.key)
        val why = texts.reason(res, f)
        val b = NotificationCompat.Builder(context, channel(if (found) DONE else PROBLEMS))
            .setSmallIcon(R.drawable.ic_stat_ddm)
            .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
            .setContentTitle(texts.headline(res, f))
            .setContentText(why ?: texts.name(f))
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setContentIntent(openComputer(f.computer, id))
        if (why != null) {
            b.setStyle(NotificationCompat.BigTextStyle().bigText(why))
                .setSubText(texts.name(f))
            if (texts.again(f) && f.link.isNotEmpty()) {
                b.addAction(0, context.getString(R.string.action_try_again), ActionsReceiver.postRetry(context, f.computer, f.share, id + 1, f.torrent))
            }
            texts.page(f)?.let { b.addAction(0, context.getString(R.string.action_open_post), openLink(it, id + 2)) }
        }
        nm.notify(id, b.build())
    }

    /** A post or a [torrent] sent again from its notification: the computer looks at it (replaced
     *  by [postLooked]). */
    fun postLooking(computer: String, name: String, link: String, torrent: Boolean = false) {
        if (!allowed()) return
        val id = postId(link)
        nm.notify(
            id,
            NotificationCompat.Builder(context, channel(DONE))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(context.getString(if (torrent) R.string.torrent_looking else R.string.post_looking, name))
                .setContentText(ke.co.kavangi.dannex.naming.Links.magnetName(link).takeIf { torrent } ?: link)
                .setSilent(true)
                .setOnlyAlertOnce(true)
                .setAutoCancel(true)
                .setProgress(0, 0, true)
                .setCategory(NotificationCompat.CATEGORY_PROGRESS)
                // Never left turning: gone when the phone stops asking (PostLooks.Pace.giveUpMs).
                .setTimeoutAfter(10 * 60_000L)
                .setContentIntent(openComputer(computer, id))
                .build(),
        )
    }

    /** A post's notification gone (nothing more will be said of it): [key] its link, or
     *  [ke.co.kavangi.dannex.remote.PostLooks.Followed.key]. */
    fun cancelPost(key: String) = nm.cancel(postId(key))

    /** A post sent again from its notification didn't go: why, in its place. */
    fun postNotSent(link: String, title: String, text: String) {
        if (!allowed()) return
        nm.notify(
            postId(link),
            NotificationCompat.Builder(context, channel(PROBLEMS))
                .setSmallIcon(R.drawable.ic_stat_ddm)
                .setColor(ContextCompat.getColor(context, R.color.ddm_accent))
                .setContentTitle(title)
                .setContentText(text)
                .setStyle(NotificationCompat.BigTextStyle().bigText(text))
                .setAutoCancel(true)
                .setContentIntent(openApp(request = postId(link)))
                .build(),
        )
    }

    /** Open the app at computer [computer]'s list. */
    private fun openComputer(computer: String, request: Int): PendingIntent =
        PendingIntent.getActivity(
            context,
            request,
            Intent(context, MainActivity::class.java).apply {
                action = MainActivity.ACTION_SHOW
                flags = Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP
                putExtra(MainActivity.EXTRA_COMPUTER, computer)
            },
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    /** Open [link] in the app Android picks for it (the browser, the site's own app). */
    private fun openLink(link: String, request: Int): PendingIntent =
        PendingIntent.getActivity(
            context,
            request,
            Intent(Intent.ACTION_VIEW, link.toUri()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

    fun cancel(id: Long) {
        progressShown -= id
        nm.cancel(notificationId(id))
    }

    /** Downloads whose notification shows their progress now. */
    internal val progressShown: MutableSet<Long> = java.util.Collections.newSetFromMap(java.util.concurrent.ConcurrentHashMap())

    companion object {
        const val ACTIVE = "active"
        const val DONE = "done"
        const val SENT = "sent"
        const val PROBLEMS = "problems"
        const val ACTIVE_ID = 1
        const val UPDATE_ID = 7
        const val BEHIND_ID = 8

        fun notificationId(id: Long) = 1000 + (id % 1_000_000).toInt() * 2

        /** A post's notification (one per address; past the downloads' and uploads' numbers),
         *  its two buttons' requests the next two numbers. */
        fun postId(link: String) = 2_100_000 + (link.hashCode() and 0xFFFF) * 3
    }
}
