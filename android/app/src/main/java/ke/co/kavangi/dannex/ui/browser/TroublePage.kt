package ke.co.kavangi.dannex.ui.browser

import android.content.Context
import android.content.ContextWrapper
import android.graphics.Color
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.GppBad
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.CertLook
import ke.co.kavangi.dannex.browser.Failure
import ke.co.kavangi.dannex.browser.Trouble
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.theme.Ddm

/**
 * In the place of a page that didn't open: why, and what can be done. A site whose certificate
 * isn't good has no way past: only back. [onPlain]: the address was typed without `https://` and
 * didn't answer with it, so the person may try it without.
 */
@Composable
fun TroublePage(f: Failure, certificate: CertLook?, onAgain: () -> Unit, onBack: () -> Unit, onPlain: (() -> Unit)? = null) {
    val c = Ddm.colors
    val host = ltr(Address.host(f.url) ?: f.url.take(100))
    Column(
        Modifier.fillMaxSize().background(c.page).pointerInput(Unit) {}.verticalScroll(rememberScrollState())
            .padding(top = TopBarHeight, bottom = BottomBarHeight + BottomBarGap + 24.dp).testTag("browser-trouble"),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center,
    ) {
        if (f.why == Trouble.NOT_SAFE) {
            NotSafe(f, host, certificate, onBack)
            return@Column
        }
        val (title, text) = when (f.why) {
            Trouble.OFFLINE -> stringResource(R.string.browser_offline) to stringResource(R.string.browser_offline_text)
            Trouble.NO_SITE -> stringResource(R.string.browser_no_site, host) to stringResource(R.string.browser_no_site_text)
            Trouble.NO_ANSWER -> stringResource(R.string.browser_no_answer, host) to stringResource(if (onPlain != null) R.string.browser_no_answer_plain else R.string.browser_no_answer_text)
            Trouble.STOPPED -> stringResource(R.string.browser_stopped_title) to stringResource(R.string.browser_stopped_text)
            else -> stringResource(R.string.browser_other_title) to (f.detail?.let { stringResource(R.string.browser_other_detail, it) } ?: stringResource(R.string.browser_no_answer_text))
        }
        val scene = when (f.why) {
            Trouble.OFFLINE -> Scene.OFFLINE
            Trouble.STOPPED -> Scene.PHONE
            else -> Scene.SEARCH
        }
        EmptyState(title, text, scene = scene) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                PillButton(stringResource(R.string.action_try_again), Modifier.testTag("browser-again"), onClick = onAgain)
                if (onPlain != null) TextButton(onClick = onPlain) { Text(stringResource(R.string.browser_try_plain), style = MaterialTheme.typography.labelLarge, color = c.accent, textAlign = TextAlign.Center) }
            }
        }
    }
}

@Composable
private fun NotSafe(f: Failure, host: String, certificate: CertLook?, onBack: () -> Unit) {
    val c = Ddm.colors
    var details by remember { mutableStateOf(false) }
    Column(Readable.padding(horizontal = 32.dp, vertical = 20.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Box(Modifier.size(96.dp).clip(CircleShape).background(c.bad.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
            Icon(Icons.Rounded.GppBad, contentDescription = null, tint = c.bad, modifier = Modifier.size(50.dp))
        }
        Spacer(Modifier.height(4.dp))
        Text(stringResource(R.string.browser_not_safe, host), style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center)
        f.problem?.let { Text(problemText(it), style = MaterialTheme.typography.bodyLarge, textAlign = TextAlign.Center) }
        Text(stringResource(R.string.browser_not_safe_text), style = MaterialTheme.typography.bodyMedium, color = c.textSecondary, textAlign = TextAlign.Center)
        Spacer(Modifier.height(4.dp))
        PillButton(stringResource(R.string.browser_go_back), Modifier.testTag("browser-go-back"), onClick = onBack)
        if (certificate != null) SoftButton(stringResource(if (details) R.string.browser_cert_hide else R.string.browser_cert_show)) { details = !details }
    }
    if (details && certificate != null) Card(Modifier.fillMaxWidth()) { Column(Modifier.padding(vertical = 10.dp)) { CertificateLines(certificate) } }
}

/** This phone has no web view that works: said, with what to do about it. */
@Composable
internal fun NoWebView(onAgain: () -> Unit) = Box(Modifier.fillMaxSize().background(Ddm.colors.page), contentAlignment = Alignment.Center) {
    EmptyState(stringResource(R.string.browser_no_view), stringResource(R.string.browser_no_view_text), scene = Scene.PHONE) {
        PillButton(stringResource(R.string.action_try_again), onClick = onAgain)
    }
}

/**
 * A page's video over the whole screen: its view goes over the app's window, the phone's bars step
 * aside, the screen stays on. A turned phone makes a new window: the video goes over to it.
 */
@Composable
internal fun WholeVideo(b: Browser, whole: Browser.Whole) {
    val context = LocalContext.current
    DisposableEffect(whole, context) {
        val activity = context.window()
        val root = activity?.window?.decorView as? ViewGroup
        if (activity == null || root == null) {
            b.leaveWhole()
            return@DisposableEffect onDispose {}
        }
        val holder = FrameLayout(activity).apply { setBackgroundColor(Color.BLACK) }
        (whole.view.parent as? ViewGroup)?.removeView(whole.view)
        holder.addView(whole.view, FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        root.addView(holder, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        val bars = WindowInsetsControllerCompat(activity.window, root)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        bars.hide(WindowInsetsCompat.Type.systemBars())
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose {
            activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            bars.show(WindowInsetsCompat.Type.systemBars())
            holder.removeAllViews()
            root.removeView(holder)
            // The screen itself is left (not only turned): the page has its video back.
            if (!activity.isChangingConfigurations && b.whole === whole) b.leaveWhole()
        }
    }
}

private fun Context.window(): ComponentActivity? {
    var c: Context? = this
    while (c is ContextWrapper) {
        if (c is ComponentActivity) return c
        c = c.baseContext
    }
    return null
}
