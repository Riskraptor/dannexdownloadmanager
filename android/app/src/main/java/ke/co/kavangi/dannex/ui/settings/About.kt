package ke.co.kavangi.dannex.ui.settings

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ke.co.kavangi.dannex.BuildConfig
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A library in the app, its licence and who holds its copyright. */
data class Library(val name: String, val holder: String, val license: String)

/** The licence texts carried in the app (res/raw), by the names the list uses. */
object Licenses {
    const val APACHE = "Apache-2.0"
    const val MIT = "MIT"
    const val BSD3 = "BSD-3-Clause"
    const val BSL = "BSL-1.0"
    const val GPL3 = "GPL-3.0-or-later"
    const val PYTHON = "Python-2.0.1"
    const val UNLICENSE = "Unlicense"
    const val BSD2 = "BSD-2-Clause"
    const val ISC = "ISC"
    const val ZLIB = "Zlib"
    const val BZIP2 = "bzip2-1.0.6"
    const val BSD0 = "0BSD"
    const val MPL = "MPL-2.0"

    fun raw(license: String): Int = when (license) {
        APACHE -> R.raw.license_apache_2_0
        MIT -> R.raw.license_mit
        BSD3 -> R.raw.license_bsd_3_clause
        BSL -> R.raw.license_bsl_1_0
        PYTHON -> R.raw.license_python
        UNLICENSE -> R.raw.license_unlicense
        BSD2 -> R.raw.license_bsd_2_clause
        ISC -> R.raw.license_isc
        ZLIB -> R.raw.license_zlib
        BZIP2 -> R.raw.license_bzip2
        BSD0 -> R.raw.license_0bsd
        MPL -> R.raw.license_mpl_2_0
        else -> R.raw.license_gpl_3_0
    }

    /** Every library the app carries (GPL-3.0-or-later compatible, none proprietary). */
    val all = listOf(
        Library("AndroidX Core, Activity, Lifecycle", "The Android Open Source Project", APACHE),
        Library("Jetpack Compose (UI, Foundation, Material 3, Material Icons)", "The Android Open Source Project", APACHE),
        Library("AndroidX Room, WorkManager, DataStore, DocumentFile, WebKit", "The Android Open Source Project", APACHE),
        Library("AndroidX CameraX", "The Android Open Source Project", APACHE),
        Library("AndroidX Media3 (ExoPlayer, Session, UI, OkHttp, Muxer)", "The Android Open Source Project", APACHE),
        Library("Kotlin standard library, kotlinx.coroutines, kotlinx.serialization", "JetBrains s.r.o.", APACHE),
        Library("OkHttp, Okio", "Square, Inc.", APACHE),
        Library("ZXing", "ZXing authors", APACHE),
        Library("libtorrent4j", "Alden Torres", MIT),
        Library("libtorrent", "Arvid Norberg", BSD3),
        Library("Boost", "Boost contributors", BSL),
        Library("OpenSSL", "The OpenSSL Project Authors", APACHE),
        Library("iroh", "n0, inc.", MIT),
        Library("Tokio, rustls, ring, quinn and the tunnel's other Rust libraries", "Their authors", MIT),
        // What looks videos up on the phone (packVideoTools in app/build.gradle.kts).
        Library("The video helper's page reader", "Its developers (public domain)", UNLICENSE),
        Library("Python", "Python Software Foundation", PYTHON),
        Library("QuickJS", "Fabrice Bellard, Charlie Gordon", MIT),
        Library("PyCryptodome", "Helder Eijs and contributors", BSD2),
        Library("meriyah", "KFlash and others", ISC),
        Library("astring", "David Bonnet", MIT),
        Library("Expat, libffi", "The Expat maintainers; Anthony Green, Red Hat, Inc. and others", MIT),
        Library("libandroid-support, libandroid-posix-semaphore", "The Android Open Source Project, Termux", APACHE),
        Library("zlib", "Jean-loup Gailly, Mark Adler", ZLIB),
        Library("bzip2", "Julian R Seward", BZIP2),
        Library("liblzma", "The XZ Utils authors", BSD0),
        Library("adblock-rust", "Brave Software, Inc. and its contributors", MPL),
        // Not in the app: the phone fetches them from their publisher.
        Library("EasyList, EasyPrivacy (the shield's lists)", "The EasyList authors, easylist.to", GPL3),
    )
}

@Composable
fun AboutScreen(onBack: () -> Unit, openLicenses: () -> Unit, openText: (String) -> Unit) {
    val context = LocalContext.current
    LargeTitleScreen(title = stringResource(R.string.about_title), navigation = { BackButton(onBack) }) {
        item(key = "logo") {
            Column(Readable.padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Image(painterResource(R.drawable.ddm_comet_tile), contentDescription = null, modifier = Modifier.size(112.dp))
                Text(stringResource(R.string.app_name), style = MaterialTheme.typography.headlineSmall, textAlign = TextAlign.Center)
                Text(stringResource(R.string.about_version, BuildConfig.VERSION_NAME), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary)
                Text(stringResource(R.string.about_copyright), style = MaterialTheme.typography.bodyMedium)
                Text(stringResource(R.string.about_license), style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
            }
        }
        item(key = "rows") {
            Card {
                NavRow(stringResource(R.string.about_gpl), Licenses.GPL3) { openText(Licenses.GPL3) }
                OneRow(
                    title = stringResource(R.string.about_source),
                    summary = SOURCE,
                    summaryAccent = true,
                    onClick = { runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(SOURCE))) } },
                )
                OneRow(title = stringResource(R.string.about_privacy), summary = stringResource(R.string.about_privacy_text))
            }
        }
        // What others made that the app is built with: their notices, apart from the app's own.
        item(key = "others") {
            Card {
                NavRow(stringResource(R.string.licenses_title), stringResource(R.string.licenses_subtitle), onClick = openLicenses)
            }
        }
    }
}

private const val SOURCE = "https://github.com/Riskraptor/dannexdownloadmanager"

@Composable
fun LicensesScreen(onBack: () -> Unit, openText: (String) -> Unit) {
    LargeTitleScreen(title = stringResource(R.string.licenses_title), navigation = { BackButton(onBack) }) {
        item(key = "why") {
            Text(
                stringResource(R.string.licenses_text),
                style = MaterialTheme.typography.bodyMedium,
                color = Ddm.colors.textSecondary,
                modifier = Readable.padding(horizontal = 24.dp, vertical = 8.dp),
            )
        }
        itemsIndexed(Licenses.all, key = { _, l -> l.name }) { i, l ->
            CardSegment(i, Licenses.all.size) {
                NavRow(l.name, "${l.license} · ${l.holder}") { openText(l.license) }
            }
        }
    }
}

@Composable
fun LicenseTextScreen(license: String, onBack: () -> Unit) {
    val context = LocalContext.current
    val text = remember(license) {
        context.resources.openRawResource(Licenses.raw(license)).bufferedReader().use { it.readText() }
    }
    LargeTitleScreen(title = license, navigation = { BackButton(onBack) }) {
        // Long texts read better as paragraphs: each its own item, so the list scrolls smoothly.
        val paragraphs = text.split(Regex("\n\\s*\n"))
        itemsIndexed(paragraphs, key = { i, _ -> "p$i" }) { _, p ->
            Text(
                p.trim(),
                style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace, fontSize = 12.sp),
                color = Ddm.colors.text,
                modifier = Readable.padding(horizontal = 24.dp, vertical = 6.dp),
            )
        }
    }
}
