package ke.co.kavangi.dannex.ui.browser

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.util.Locale
import ke.co.kavangi.dannex.browser.Browser
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.settings.phoneLocale
import ke.co.kavangi.dannex.ui.theme.Ddm

/** Seen through at [alpha], without being laid out again. */
internal fun Modifier.graphicsAlpha(alpha: Float): Modifier = graphicsLayer { this.alpha = alpha }

/** [n] written as the app writes numbers: Latin digits in every language, as on the Downloads page. */
@Composable
internal fun numeral(n: Int): String = rememberFormats().count(n.toLong())

/** The phone's language with Latin digits, for dates and times beside the app's other numbers. */
@Composable
internal fun latinDigits(): Locale = phoneLocale().let { Locale.Builder().setLocale(it).setUnicodeLocaleKeyword("nu", "latn").build() }

/** The night capsule the browser's own words over a page stand in. */
@Composable
internal fun Modifier.nightCapsule(): Modifier {
    val c = Ddm.colors
    val shape = RoundedCornerShape(26.dp)
    return shadow(12.dp, shape, ambientColor = c.sky, spotColor = c.sky).clip(shape).background(c.navBar).border(0.7.dp, c.onSky.copy(alpha = 0.10f), shape)
}

/**
 * A site's own icon, or its first letter on a quiet tile (always the same ink for the same
 * site) while none is known: nothing is fetched for it.
 */
@Composable
fun SiteIcon(name: String, icon: Bitmap?, size: Dp = 40.dp, onNight: Boolean = false) {
    val c = Ddm.colors
    val shape = RoundedCornerShape(size * 0.3f)
    if (icon != null) {
        Box(Modifier.size(size).clip(shape).background(if (c.dark) c.onSky else c.page), contentAlignment = Alignment.Center) {
            Image(icon.asImageBitmap(), contentDescription = null, modifier = Modifier.size(size * 0.62f), contentScale = ContentScale.Fit)
        }
        return
    }
    val inks = listOf(c.accent, c.plum, c.good, c.ember, c.warn)
    val ink = inks[Math.floorMod(name.hashCode(), inks.size)]
    val tile = if (onNight) SolidColor(c.onSky.copy(alpha = 0.16f)) else Brush.verticalGradient(listOf(ink.copy(alpha = if (c.dark) 0.34f else 0.20f), ink.copy(alpha = if (c.dark) 0.14f else 0.08f)))
    Box(Modifier.size(size).clip(shape).background(tile), contentAlignment = Alignment.Center) {
        Text(
            name.firstOrNull { it.isLetterOrDigit() }?.uppercase() ?: "•",
            style = MaterialTheme.typography.titleMedium.copy(fontSize = (size.value * 0.44f).sp, fontWeight = FontWeight.Bold),
            color = if (onNight) c.onSky else if (c.dark) ink else lerp(ink, Color.Black, 0.15f), maxLines = 1, overflow = TextOverflow.Clip,
        )
    }
}

/** The start page's sign, where a page has its site's icon. */
@Composable
internal fun HomeIcon(size: Dp = 40.dp, onNight: Boolean = false) {
    val c = Ddm.colors
    Box(
        Modifier.size(size).clip(RoundedCornerShape(size * 0.3f)).background(if (onNight) c.onSky.copy(alpha = 0.16f) else c.accentSoft),
        contentAlignment = Alignment.Center,
    ) { Icon(Icons.Rounded.Home, contentDescription = null, tint = if (onNight) c.onSky else c.accent, modifier = Modifier.size(size * 0.6f)) }
}

/** [host]'s icon as the browser keeps it, once it is read. */
@Composable
internal fun Browser.iconOf(host: String?): Bitmap? {
    val icon by produceState(host?.let { pictures.iconNow(it) }, host) { if (host != null) value = pictures.iconOf(host) }
    return icon
}

/**
 * A page of the browser's own over the whole tab (its tabs, bookmarks, history): nothing under
 * it is touched or read out.
 */
@Composable
internal fun OverPage(ground: Color = Ddm.colors.page, content: @Composable BoxScope.() -> Unit) {
    Box(Modifier.fillMaxSize().background(ground).pointerInput(Unit) {}, content = content)
}

/** What a page says when there is nothing to show: in the middle, scrolled when it doesn't fit. */
@Composable
internal fun Middle(content: @Composable ColumnScope.() -> Unit) = Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing), contentAlignment = Alignment.Center) {
    Column(Modifier.fillMaxWidth().padding(vertical = 24.dp), horizontalAlignment = Alignment.CenterHorizontally, content = content)
}
