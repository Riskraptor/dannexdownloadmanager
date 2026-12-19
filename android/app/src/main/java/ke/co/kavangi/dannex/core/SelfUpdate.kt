package ke.co.kavangi.dannex.core

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.content.IntentCompat
import androidx.core.content.pm.PackageInfoCompat
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import ke.co.kavangi.dannex.BuildConfig
import ke.co.kavangi.dannex.graph
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

/**
 * The app's own updates, as DDM on a computer updates itself: found on DDM's releases page
 * ([Updates]), downloaded in the background (on Wi-Fi, or at once when asked), checked (this app,
 * a newer version, signed with the same key as the one installed), then installed with one tap:
 * the banner, or the notification that says it is ready, which opens straight into it. Android
 * asks nothing more once DDM installed itself (Android 12 and later,
 * UPDATE_PACKAGES_WITHOUT_USER_ACTION), but Google Play Protect asks to scan an app it doesn't
 * know yet before each install (Scan app, then Install): installing behind the person's back
 * would put that question over whatever they are doing, so the tap starts it. Afterwards the new
 * version starts its downloads and torrents by itself ([Updated]) and a notification says so:
 * Android lets no app reopen its own screen after replacing itself.
 */
class SelfUpdate(
    private val context: Context,
    private val scope: CoroutineScope,
    private val unmetered: () -> Boolean,
    /** Fetched and checked while the app isn't on screen: the notification that it is ready. */
    private val ready: (Updates.Available) -> Unit,
) {
    sealed interface State {
        data object Idle : State

        /** Found; fetched once on Wi-Fi, or when asked. */
        data class Found(val update: Updates.Available) : State

        data class Getting(val update: Updates.Available) : State

        /** Fetched and checked: installs when DDM is free, or when asked. */
        data class Ready(val update: Updates.Available) : State
    }

    val state = MutableStateFlow<State>(State.Idle)
    private val dir = File(context.cacheDir, "update")

    /** A newer version was found (the daily look while the app is used). */
    fun found(u: Updates.Available) {
        val s = state.value
        if ((s is State.Getting && s.update == u) || (s is State.Ready && s.update == u)) return
        state.value = State.Found(u)
        if (unmetered()) fetch(u, installNow = false)
    }

    /** The person's tap (the banner, Settings, the notification): get it now, whatever the
     *  network, then install it at once; looked for first when this process hasn't yet. */
    fun now() {
        when (val s = state.value) {
            is State.Found -> fetch(s.update, installNow = true)
            is State.Ready -> scope.launch(Dispatchers.IO) { fetched(s.update)?.let { install(it, s.update.version) } }
            is State.Idle -> scope.launch { Updates.check(Updates.source(context))?.let { fetch(it, installNow = true) } }
            is State.Getting -> Unit
        }
    }

    private fun fetch(u: Updates.Available, installNow: Boolean) {
        state.value = State.Getting(u)
        scope.launch(Dispatchers.IO) {
            val file = fetched(u)
            if (file == null) {
                state.value = State.Found(u)
                return@launch
            }
            state.value = State.Ready(u)
            if (installNow) install(file, u.version) else ready(u)
        }
    }

    /** The update's checked APK in the app's cache, downloaded if it isn't there yet; null if it
     *  can't be had or isn't this app's newer, same-signed version. */
    suspend fun fetched(u: Updates.Available): File? = withContext(Dispatchers.IO) {
        dir.mkdirs()
        val file = File(dir, "dannex-${u.version}.apk")
        if (!file.exists()) {
            dir.listFiles()?.forEach { it.delete() }
            val part = File(dir, file.name + ".part")
            val ok = runCatching {
                val client = OkHttpClient.Builder().callTimeout(10, TimeUnit.MINUTES).build()
                client.newCall(Request.Builder().url(u.url).build()).execute().use { res ->
                    if (!res.isSuccessful) return@use false
                    part.outputStream().use { out -> res.body.byteStream().copyTo(out) }
                    part.renameTo(file)
                }
            }.getOrDefault(false)
            if (!ok) {
                part.delete()
                return@withContext null
            }
        }
        if (matches(file)) file else null.also { file.delete() }
    }

    /** Whether [file] is this app, newer, and signed with the key the installed one has. */
    @Suppress("DEPRECATION")
    private fun matches(file: File): Boolean = runCatching {
        val pm = context.packageManager
        val flags = if (Build.VERSION.SDK_INT >= 28) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES
        val got = pm.getPackageArchiveInfo(file.path, flags) ?: return false
        val mine = pm.getPackageInfo(context.packageName, flags)
        got.packageName == context.packageName &&
            PackageInfoCompat.getLongVersionCode(got) > PackageInfoCompat.getLongVersionCode(mine) &&
            signers(mine).isNotEmpty() && signers(got) == signers(mine)
    }.getOrDefault(false)

    @Suppress("DEPRECATION")
    private fun signers(p: PackageInfo): Set<String> {
        val sigs = if (Build.VERSION.SDK_INT >= 28) p.signingInfo?.apkContentsSigners else p.signatures
        val sha = MessageDigest.getInstance("SHA-256")
        return sigs.orEmpty().map { s -> sha.digest(s.toByteArray()).joinToString("") { "%02x".format(it) } }.toSet()
    }

    /** Hands [file] to Android's package installer; [InstallResult] hears how it went. */
    fun install(file: File, version: String) {
        runCatching {
            val installer = context.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                setAppPackageName(context.packageName)
                // Android 12 and later: no question once DDM installed itself before.
                if (Build.VERSION.SDK_INT >= 31) setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
            val id = installer.createSession(params)
            installer.openSession(id).use { session ->
                session.openWrite("base.apk", 0, file.length()).use { out ->
                    file.inputStream().use { it.copyTo(out) }
                    session.fsync(out)
                }
                // Mutable: the installer adds its answer (and the question to ask) to it.
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or (if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0)
                val answer = PendingIntent.getBroadcast(
                    context, id, Intent(context, InstallResult::class.java).putExtra(EXTRA_VERSION, version), flags,
                )
                session.commit(answer.intentSender)
            }
        }
    }

    companion object {
        const val EXTRA_VERSION = "ke.co.kavangi.dannex.UPDATE_VERSION"
        private const val WORK = "ddm-update"

        /** The app, opened straight into installing the update ready (the notification's tap). */
        fun installIntent(context: Context): Intent =
            Intent(context, ke.co.kavangi.dannex.MainActivity::class.java)
                .setAction(ke.co.kavangi.dannex.MainActivity.ACTION_INSTALL_UPDATE)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)

        /** The daily look in the background (on Wi-Fi, the battery not low), or none. */
        fun schedule(context: Context, on: Boolean) {
            val wm = WorkManager.getInstance(context)
            if (!on) {
                wm.cancelUniqueWork(WORK)
                return
            }
            val request = PeriodicWorkRequestBuilder<UpdateWorker>(1, TimeUnit.DAYS)
                .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.UNMETERED).setRequiresBatteryNotLow(true).build())
                .setBackoffCriteria(BackoffPolicy.LINEAR, 30, TimeUnit.MINUTES)
                .build()
            wm.enqueueUniquePeriodicWork(WORK, ExistingPeriodicWorkPolicy.KEEP, request)
        }
    }
}

/** Once a day in the background (Wi-Fi): look, fetch and check, then say it is ready. */
class UpdateWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val g = applicationContext.graph
        if (!g.settings.flow.value.checkUpdates) return Result.success()
        val u = Updates.check(Updates.source(applicationContext)) ?: return Result.success()
        g.selfUpdate.fetched(u) ?: return Result.retry()
        g.selfUpdate.state.value = SelfUpdate.State.Ready(u)
        if (!g.onScreen) g.notices.updateReady(u.version, SelfUpdate.installIntent(applicationContext))
        return Result.success()
    }
}

/** Android's package installer's answer: installed, or the one tap it asks for. */
class InstallResult : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val g = context.graph
        val version = intent.getStringExtra(SelfUpdate.EXTRA_VERSION).orEmpty()
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val ask = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java) ?: return
                ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                // On screen: Android's question at once. Else a notification that opens it.
                if (!(g.onScreen && runCatching { context.startActivity(ask) }.isSuccess)) g.notices.updateReady(version, ask)
            }
            // The new version starts by itself ([Updated]).
            PackageInstaller.STATUS_SUCCESS -> Unit
            // Refused or failed (no space, the person said no): the banner offers it again.
            else -> Unit
        }
    }
}

/** The app was just updated: its downloads and torrents start again (the process's start does
 *  that), and a notification says so. */
class Updated : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val g = context.graph
        // Android lets the transfers' service start from here.
        ke.co.kavangi.dannex.downloads.TransfersWorker.letInForAMoment()
        g.downloads.poke()
        g.notices.updated(BuildConfig.VERSION_NAME)
        File(context.cacheDir, "update").deleteRecursively()
    }
}
