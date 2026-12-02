package ke.co.kavangi.dannex.ui.settings

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings

/**
 * Who opens magnet links and .torrent files on this phone: DDM, another app (uTorrent…), or
 * nobody chosen yet (Android asks each time). DDM never takes the choice itself: Settings shows
 * it and opens Android's own page for the person to choose.
 */
object TorrentDefault {
    sealed interface Who {
        data object Ddm : Who
        data class Other(val label: String, val pkg: String) : Who
        data object Asks : Who
    }

    private const val SAMPLE = "magnet:?xt=urn:btih:0000000000000000000000000000000000000000"

    fun who(context: Context): Who {
        val pm = context.packageManager
        val view = Intent(Intent.ACTION_VIEW, Uri.parse(SAMPLE)).addCategory(Intent.CATEGORY_BROWSABLE)
        val best = runCatching {
            if (Build.VERSION.SDK_INT >= 33) pm.resolveActivity(view, PackageManager.ResolveInfoFlags.of(PackageManager.MATCH_DEFAULT_ONLY.toLong()))
            else @Suppress("DEPRECATION") pm.resolveActivity(view, PackageManager.MATCH_DEFAULT_ONLY)
        }.getOrNull() ?: return Who.Asks
        val pkg = best.activityInfo?.packageName ?: return Who.Asks
        return when {
            pkg == context.packageName -> Who.Ddm
            // The system's chooser: nobody chosen yet.
            pkg == "android" || best.activityInfo.name.contains("Resolver") -> Who.Asks
            else -> Who.Other(best.loadLabel(pm).toString(), pkg)
        }
    }

    /** Android's "Open by default" page for [pkg] (DDM's own by default). */
    fun openSettings(context: Context, pkg: String = context.packageName) {
        val uri = Uri.parse("package:$pkg")
        val byDefault = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            Intent(Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS, uri)
        } else {
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, uri)
        }
        try {
            context.startActivity(byDefault.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        } catch (_: ActivityNotFoundException) {
            context.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, uri).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }
}
