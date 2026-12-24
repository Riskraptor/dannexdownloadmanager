package ke.co.kavangi.dannex.browser

import android.app.role.RoleManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings

/**
 * Dannex as the phone's browser (Settings → Browser → Open web links in DDM). Off, Android never
 * offers it for a web link; on, it is one of the phone's browsers, and Android is asked, once, to
 * make it the one: that answer is the person's, given in Android's own words.
 */
object OpensLinks {
    /** The manifest's second name for the app's screen, the one that opens web links. */
    private fun name(context: Context) = ComponentName(context, "ke.co.kavangi.dannex.OpensLinks")

    /** Whether Android offers Dannex for web links. */
    fun on(context: Context): Boolean = runCatching {
        context.packageManager.getComponentEnabledSetting(name(context)) == PackageManager.COMPONENT_ENABLED_STATE_ENABLED
    }.getOrDefault(false)

    fun set(context: Context, on: Boolean) {
        val state = if (on) PackageManager.COMPONENT_ENABLED_STATE_ENABLED else PackageManager.COMPONENT_ENABLED_STATE_DEFAULT
        runCatching { context.packageManager.setComponentEnabledSetting(name(context), state, PackageManager.DONT_KILL_APP) }
    }

    /** Whether a web link of any app opens in Dannex with no question. */
    fun isTheOne(context: Context): Boolean {
        if (!on(context)) return false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val roles = context.getSystemService(RoleManager::class.java)
            if (roles != null && roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) return roles.isRoleHeld(RoleManager.ROLE_BROWSER)
        }
        val any = Intent(Intent.ACTION_VIEW, Uri.parse("https://example.org/")).addCategory(Intent.CATEGORY_BROWSABLE)
        return context.packageManager.resolveActivity(any, PackageManager.MATCH_DEFAULT_ONLY)?.activityInfo?.packageName == context.packageName
    }

    /** Android's own question, or its page of default apps; null where a phone has neither (Android 6: it asks at the next link). */
    fun ask(context: Context): Intent? {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val roles = context.getSystemService(RoleManager::class.java)
            if (roles != null && roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) return roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER)
        }
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) Intent(Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS) else null
    }
}
