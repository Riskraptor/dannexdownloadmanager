package ke.co.kavangi.dannex.ui.shots

import android.content.res.Configuration
import android.graphics.Bitmap
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import ke.co.kavangi.dannex.core.AppLanguage
import ke.co.kavangi.dannex.data.ThemeChoice
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.DdmTheme
import org.junit.Assume
import java.io.File
import java.util.Locale

/**
 * Pictures of the app's screens, drawn on the computer (Robolectric's native graphics), for
 * reviews: `-PddmShots=<folder>` writes them there; without it, the picture tests are skipped
 * (the everyday test run stays fast).
 */
object Shots {
    val dir: File? get() = System.getProperty("ddm.shots")?.takeIf { it.isNotBlank() }?.let(::File)

    fun requireOn() = Assume.assumeTrue("pictures only with -PddmShots", dir != null)
}

/** One way to look at a screen: its theme, language, text size. */
data class Look(val suffix: String, val dark: Boolean, val language: String = "en", val fontScale: Float = 1f) {
    companion object {
        val DARK = Look("dark", dark = true)
        val LIGHT = Look("light", dark = false)

        /** Right to left (Arabic), dark. */
        val RTL = Look("ar-dark", dark = true, language = "ar")

        /** A long language (German) with the system's large text, light. */
        val LONG = Look("de-large-light", dark = false, language = "de", fontScale = 1.3f)
        val ALL = listOf(DARK, LIGHT, RTL, LONG)
    }
}

/**
 * Draws [content] once per look and saves each as `<name>-<look>.png` in [sub] of the pictures'
 * folder. Time is moved on by hand ([settleMs]) so endless animations (a download's comet) are
 * pictured mid-flight instead of keeping the test waiting.
 */
fun ComposeContentTestRule.shoot(
    sub: String,
    name: String,
    looks: List<Look> = Look.ALL,
    settleMs: Long = 1_600,
    capture: ComposeContentTestRule.() -> SemanticsNodeInteraction = { onRoot() },
    content: @Composable () -> Unit,
) {
    val out = File(Shots.dir ?: return, sub).apply { mkdirs() }
    var look by mutableStateOf(looks.first())
    mainClock.autoAdvance = false
    setContent {
        key(look) { Dressed(look) { content() } }
    }
    for (l in looks) {
        look = l
        // The new look composed and drawn (two frames), then its animations moved on.
        mainClock.advanceTimeByFrame()
        waitForIdle()
        mainClock.advanceTimeBy(settleMs)
        mainClock.advanceTimeByFrame()
        waitForIdle()
        val img = capture().captureToImage().asAndroidBitmap()
        File(out, "$name-${l.suffix}.png").outputStream().use { img.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }
}

@Composable
private fun Dressed(look: Look, content: @Composable () -> Unit) {
    val base = LocalContext.current
    val config = Configuration(LocalConfiguration.current).apply {
        setLocale(AppLanguage.latin(Locale.forLanguageTag(look.language)))
        fontScale = look.fontScale
        uiMode = (uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or
            if (look.dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
    }
    val context = base.createConfigurationContext(config)
    val density = LocalDensity.current
    CompositionLocalProvider(
        LocalContext provides context,
        LocalResources provides context.resources,
        LocalConfiguration provides config,
        LocalDensity provides Density(density.density, look.fontScale),
        LocalLayoutDirection provides if (look.language == "ar") LayoutDirection.Rtl else LayoutDirection.Ltr,
    ) {
        DdmTheme(if (look.dark) ThemeChoice.DARK else ThemeChoice.LIGHT) {
            Box(Modifier.fillMaxSize().background(Ddm.colors.page)) { content() }
        }
    }
}
