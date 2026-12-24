package ke.co.kavangi.dannex.ui.browser

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.GppMaybe
import androidx.compose.material.icons.rounded.LocationOn
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.LockOpen
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.OndemandVideo
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material.icons.rounded.Videocam
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.text.DateFormat
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.browser.Address
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.browser.CertLook
import ke.co.kavangi.dannex.browser.CertProblem
import ke.co.kavangi.dannex.browser.Lock
import ke.co.kavangi.dannex.browser.Shield
import ke.co.kavangi.dannex.browser.SiteEntity
import ke.co.kavangi.dannex.browser.Tab
import ke.co.kavangi.dannex.browser.Use
import ke.co.kavangi.dannex.browser.certificate
import ke.co.kavangi.dannex.browser.says
import ke.co.kavangi.dannex.browser.with
import ke.co.kavangi.dannex.ui.ltr
import ke.co.kavangi.dannex.ui.oneui.Divider
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.phone.InfoLine
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.CardShape
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush
import kotlinx.coroutines.launch

// ---- the shield ---------------------------------------------------------------------------------

/** The shield on this site: what it stopped, and lowering it where a page looks wrong. */
@Composable
internal fun ShieldSheet(b: Browser, t: Tab, openSettings: () -> Unit, onDismiss: () -> Unit) {
    val scope = rememberCoroutineScope()
    val state by b.shield.state.collectAsStateWithLifecycle()
    val s by b.settings.flow.collectAsStateWithLifecycle()
    val week by remember(b) { b.week() }.collectAsStateWithLifecycle(0)
    val sites by b.sites.all.collectAsStateWithLifecycle()
    val site = Address.site(t.url)
    val down = remember(sites, site, t.stopped) { b.sites.of(site, t.isPrivate).shieldDown }
    Sheet(onDismiss) {
        ShieldContent(
            site = site, state = state, on = s.shield, here = !down, stopped = t.stopped, week = week,
            onHere = { up ->
                b.shieldHere(t, up)
                onDismiss()
            },
            onEverywhere = { scope.launch { b.settings.update { it.copy(shield = true) } } },
            onFetch = { scope.launch { b.shield.update() } },
            openSettings = openSettings,
        )
    }
}

@Composable
fun ShieldContent(
    /** null on the start page: only the week is told. */
    site: String?,
    state: Shield.State,
    on: Boolean,
    here: Boolean,
    stopped: Int,
    week: Int,
    onHere: (Boolean) -> Unit = {},
    onEverywhere: () -> Unit = {},
    onFetch: () -> Unit = {},
    openSettings: () -> Unit = {},
) {
    val c = Ddm.colors
    val fmt = rememberFormats()
    val up = state == Shield.State.UP && on && here
    Row(
        Modifier.padding(horizontal = 12.dp, vertical = 6.dp).fillMaxWidth().clip(CardShape).background(c.skyBrush()).border(0.7.dp, c.onSky.copy(alpha = 0.08f), CardShape)
            .padding(horizontal = 22.dp, vertical = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Box(Modifier.heightIn(min = 40.dp), contentAlignment = Alignment.Center) {
            Icon(Icons.Rounded.Shield, contentDescription = null, tint = if (up) c.amber else c.onSkySecondary, modifier = Modifier.size(34.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Box(Modifier.heightIn(min = 40.dp), contentAlignment = Alignment.CenterStart) {
                if (up && site != null) Text(fmt.count(stopped.toLong()), style = MaterialTheme.typography.headlineLarge, color = c.head)
                else Text(stringResource(if (up) R.string.browser_shield_up else R.string.browser_shield_down), style = MaterialTheme.typography.titleLarge, color = c.onSky)
            }
            if (up && site != null) Text(pluralStringResource(R.plurals.browser_stopped_here, stopped), style = MaterialTheme.typography.bodyMedium, color = c.onSky)
            if (state == Shield.State.UP) {
                Text(
                    if (week == 0) stringResource(R.string.browser_shield_week_none) else pluralStringResource(R.plurals.browser_week_count, week, fmt.count(week.toLong())),
                    style = MaterialTheme.typography.bodySmall, color = c.onSkySecondary,
                )
            }
        }
    }
    when {
        state == Shield.State.ABSENT -> Note(Icons.Rounded.Shield, stringResource(R.string.browser_shield_absent), c.textSecondary)
        !on -> {
            Note(Icons.Rounded.Shield, stringResource(R.string.browser_shield_off_everywhere), c.textSecondary)
            SoftButton(stringResource(R.string.browser_shield_raise), Modifier.padding(horizontal = 24.dp, vertical = 6.dp), onClick = onEverywhere)
        }
        state == Shield.State.FAILED -> {
            Note(Icons.Rounded.Shield, stringResource(R.string.browser_shield_failed), c.warn)
            SoftButton(stringResource(R.string.action_try_again), Modifier.padding(horizontal = 24.dp, vertical = 6.dp), onClick = onFetch)
        }
        state != Shield.State.UP -> Note(Icons.Rounded.Shield, stringResource(R.string.browser_shield_fetching), c.textSecondary)
        site != null -> {
            SwitchRow(
                stringResource(R.string.browser_shield_here, ltr(site)), here, onHere,
                summary = stringResource(if (here) R.string.browser_shield_wrong else R.string.browser_shield_down_text),
            )
        }
    }
    Divider()
    NavRow(stringResource(R.string.browser_shield_settings), onClick = openSettings)
    Spacer(Modifier.height(12.dp))
}

// ---- the site -----------------------------------------------------------------------------------

/** How the page is connected, its certificate, and what the site may use. */
@Composable
internal fun SiteSheet(b: Browser, t: Tab, openElsewhere: () -> Unit, onDismiss: () -> Unit) {
    val origin = Address.origin(t.url)
    val sites by b.sites.all.collectAsStateWithLifecycle()
    // A private tab's choices aren't in the list that is kept: each change is read anew.
    var changes by remember { mutableStateOf(0) }
    val entity = remember(sites, origin, changes) { b.sites.of(origin, t.isPrivate) }
    Sheet(onDismiss) {
        SiteContent(
            host = t.host.orEmpty(), lock = t.lock, certificate = remember(t.url, t.progress) { b.certificate(t) }, problem = t.failure?.problem,
            site = entity,
            onUse = { use, answer ->
                b.sites.change(origin, t.isPrivate) { it.with(use, answer) }
                changes++
            },
            onWindows = if (b.sites.of(Address.site(t.url), t.isPrivate).popups) {
                {
                    b.sites.change(Address.site(t.url), t.isPrivate) { it.copy(popups = false) }
                    changes++
                }
            } else {
                null
            },
            openElsewhere = openElsewhere,
        )
    }
}

private val USES = mapOf(
    Use.LOCATION to (Icons.Rounded.LocationOn to R.string.browser_use_location),
    Use.CAMERA to (Icons.Rounded.Videocam to R.string.browser_use_camera),
    Use.MICROPHONE to (Icons.Rounded.Mic to R.string.browser_use_microphone),
    Use.PROTECTED_VIDEO to (Icons.Rounded.OndemandVideo to R.string.browser_use_protected),
)

internal fun iconOf(use: Use): ImageVector = USES.getValue(use).first
internal fun nameOf(use: Use): Int = USES.getValue(use).second

@Composable
internal fun problemText(p: CertProblem): String = stringResource(
    when (p) {
        CertProblem.EXPIRED -> R.string.browser_cert_expired
        CertProblem.TOO_EARLY -> R.string.browser_cert_early
        CertProblem.OTHER_SITE -> R.string.browser_cert_other
        CertProblem.UNTRUSTED -> R.string.browser_cert_untrusted
        CertProblem.INVALID -> R.string.browser_cert_invalid
    },
)

@Composable
fun SiteContent(
    host: String,
    lock: Lock,
    certificate: CertLook?,
    problem: CertProblem?,
    site: SiteEntity,
    onUse: (Use, Boolean?) -> Unit = { _, _ -> },
    onWindows: (() -> Unit)? = null,
    openElsewhere: () -> Unit = {},
) {
    val c = Ddm.colors
    var details by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        val (icon, tint) = when (lock) {
            Lock.SECURE -> Icons.Rounded.Lock to c.good
            Lock.OPEN -> Icons.Rounded.LockOpen to c.warn
            Lock.BROKEN -> Icons.Rounded.GppMaybe to c.bad
        }
        Box(Modifier.size(46.dp).clip(androidx.compose.foundation.shape.CircleShape).background(tint.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(25.dp))
        }
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(ltr(host), style = MaterialTheme.typography.titleLarge)
            Text(
                when {
                    problem != null -> problemText(problem)
                    lock == Lock.SECURE -> stringResource(R.string.browser_secure_text)
                    else -> stringResource(R.string.browser_open_text)
                },
                style = MaterialTheme.typography.bodyMedium, color = c.textSecondary,
            )
        }
    }
    if (certificate != null) {
        OneRow(
            stringResource(R.string.browser_certificate), summary = certificate.issuer?.let { stringResource(R.string.browser_cert_by, it) },
            leading = { Icon(Icons.Rounded.VerifiedUser, contentDescription = null, tint = c.textSecondary, modifier = Modifier.size(24.dp)) },
            trailing = { Icon(if (details) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore, contentDescription = null, tint = c.textSecondary) },
            modifier = Modifier.testTag("browser-certificate"), onClick = { details = !details },
        )
        if (details) CertificateLines(certificate)
    }
    Divider()
    Text(
        stringResource(R.string.browser_site_uses), style = MaterialTheme.typography.labelMedium, color = c.textSecondary,
        modifier = Modifier.padding(start = 24.dp, end = 24.dp, top = 16.dp, bottom = 4.dp),
    )
    for (use in Use.entries) {
        val now = site.says(use)
        // Each tap goes on to the next answer: asked, allowed, never.
        OneRow(
            title = stringResource(nameOf(use)), leading = { Icon(iconOf(use), contentDescription = null, tint = c.textSecondary, modifier = Modifier.size(24.dp)) },
            summary = stringResource(if (now == null) R.string.browser_use_ask else if (now) R.string.browser_use_yes else R.string.browser_use_no), summaryAccent = now != null,
            onClick = { onUse(use, if (now == null) true else if (now) false else null) },
        )
    }
    if (onWindows != null) OneRow(stringResource(R.string.browser_windows), summary = stringResource(R.string.browser_use_yes), summaryAccent = true, onClick = onWindows)
    Divider()
    OneRow(
        stringResource(R.string.browser_open_elsewhere), leading = { Icon(Icons.AutoMirrored.Rounded.OpenInNew, contentDescription = null, tint = c.textSecondary, modifier = Modifier.size(24.dp)) },
        onClick = openElsewhere,
    )
    Spacer(Modifier.height(12.dp))
}

/** A certificate, line by line; what it doesn't say isn't shown. */
@Composable
internal fun CertificateLines(l: CertLook) {
    val locale = latinDigits()
    val date = remember(locale) { DateFormat.getDateInstance(DateFormat.MEDIUM, locale) }
    l.site?.let { InfoLine(stringResource(R.string.browser_cert_for), ltr(it)) }
    l.organisation?.let { InfoLine(stringResource(R.string.browser_cert_org), it) }
    l.issuer?.let { InfoLine(stringResource(R.string.browser_cert_issuer), it) }
    if (l.from != null && l.until != null) {
        InfoLine(stringResource(R.string.browser_cert_valid), stringResource(R.string.browser_cert_dates, date.format(l.from), date.format(l.until)))
    }
    if (l.names.isNotEmpty()) {
        val more = if (l.more > 0) " " + pluralStringResource(R.plurals.browser_cert_more, l.more, numeral(l.more)) else ""
        InfoLine(stringResource(R.string.browser_cert_names), l.names.joinToString(", ") { ltr(it) } + more)
    }
    l.fingerprint?.let { InfoLine(stringResource(R.string.browser_cert_print), ltr(it)) }
}
