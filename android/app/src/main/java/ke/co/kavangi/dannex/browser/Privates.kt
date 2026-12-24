package ke.co.kavangi.dannex.browser

import android.annotation.SuppressLint
import android.os.Build
import android.webkit.CookieManager
import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebStorage
import android.webkit.WebView
import androidx.webkit.Profile
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

/** Whether the phone's web view has [feature]; no when there is no web view at all. */
internal fun has(feature: String): Boolean = runCatching { WebViewFeature.isFeatureSupported(feature) }.getOrDefault(false)

/**
 * What sites keep on the phone (cookies, storage), for the browser's tabs and for its private
 * ones: those have a web view profile of their own, cleared when the last of them closes. An
 * older web view has no profiles: private tabs share the sign-ins of the others then, and say so.
 */
internal object Privates {
    private const val NAME = "private"

    /** Private tabs keep their cookies apart on this phone. */
    val apart: Boolean by lazy { has(WebViewFeature.MULTI_PROFILE) }

    @SuppressLint("RequiresFeature")
    private fun profile(make: Boolean): Profile? = if (!apart) null else runCatching {
        ProfileStore.getInstance().let { if (make) it.getOrCreateProfile(NAME) else it.getProfile(NAME) }
    }.getOrNull()

    /** Before anything else is done with [w]: its profile can't be changed later. */
    @SuppressLint("RequiresFeature")
    fun take(b: Browser, w: WebView) {
        val p = profile(make = true) ?: return
        WebViewCompat.setProfile(w, p.name)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) runCatching { watch(b, p.serviceWorkerController) }
    }

    // profile() is null where the phone lacks the feature.
    @SuppressLint("RequiresFeature")
    fun cookies(isPrivate: Boolean): CookieManager? = runCatching { if (isPrivate && apart) profile(make = true)?.cookieManager else CookieManager.getInstance() }.getOrNull()

    /** The last private tab closed: nothing of them stays. */
    @SuppressLint("RequiresFeature")
    fun clear() {
        val p = profile(make = false) ?: return
        runCatching {
            p.cookieManager.removeAllCookies(null)
            p.cookieManager.flush()
            p.webStorage.deleteAllData()
            p.geolocationPermissions.clearAll()
        }
    }

    /** Private tabs of a process that was stopped: their profile goes before it is used again. */
    @SuppressLint("RequiresFeature")
    fun clearLeft() {
        if (!apart) return
        runCatching { if (NAME in ProfileStore.getInstance().allProfileNames) ProfileStore.getInstance().deleteProfile(NAME) }.onFailure { clear() }
    }

    /** Every site's cookies and storage, of the usual tabs (the person is signed out everywhere). */
    fun clearSites() {
        runCatching {
            CookieManager.getInstance().apply {
                removeAllCookies(null)
                flush()
            }
            WebStorage.getInstance().deleteAllData()
            android.webkit.GeolocationPermissions.getInstance().clearAll()
        }
    }

    /** The shield holds for what a page's own background workers ask for too. */
    fun workers(b: Browser) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) return
        runCatching { watch(b, ServiceWorkerController.getInstance()) }
    }

    @androidx.annotation.RequiresApi(Build.VERSION_CODES.N)
    private fun watch(b: Browser, c: ServiceWorkerController) {
        c.serviceWorkerWebSettings.allowFileAccess = false
        c.serviceWorkerWebSettings.allowContentAccess = false
        c.setServiceWorkerClient(object : ServiceWorkerClient() {
            override fun shouldInterceptRequest(request: WebResourceRequest): WebResourceResponse? {
                // A worker belongs to a site, not to a tab: its own site is the page it asks for.
                val from = request.requestHeaders.orEmpty().entries.firstOrNull { it.key.equals("Referer", true) || it.key.equals("Origin", true) }?.value ?: return null
                val url = request.url.toString()
                if (!b.shieldFor(from) || !b.shield.blocks(url, from, RequestKind.of(url, request.requestHeaders.orEmpty(), false))) return null
                b.figures.stopped()
                return PageClient.nothing()
            }
        })
    }
}
