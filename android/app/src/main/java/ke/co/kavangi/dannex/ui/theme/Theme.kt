package ke.co.kavangi.dannex.ui.theme

import android.graphics.Typeface
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ke.co.kavangi.dannex.data.Accent
import ke.co.kavangi.dannex.data.Motion
import ke.co.kavangi.dannex.data.ThemeChoice

/**
 * DDM's own colours: the Comet's inks, the same as its icon, the desktop and the website. A night
 * sky (deep indigo in the dark theme, a pale lobby with a night band in the light one); the comet
 * itself, a cream head with an amber and ember tail, is what moves (a download's progress, the
 * main action, the moments worth a spark); DDM's blue picks and links; plum marks the person's
 * computers (the other end of a send). Never the phone's dynamic colours.
 */
@Immutable
data class DdmColors(
    val page: Color,
    val card: Color,
    val cardPressed: Color,
    val raised: Color,
    val divider: Color,
    val text: Color,
    val textSecondary: Color,
    /** DDM's blue: what is picked (a tab, a chip, a switch), links, focus. */
    val accent: Color,
    val onAccent: Color,
    val accentSoft: Color,
    val good: Color,
    val warn: Color,
    val bad: Color,
    val track: Color,
    val navBar: Color,
    val dark: Boolean,
    /** The night band (the Phone tab's Now panel, the tab bar, the first run): night in both themes. */
    val sky: Color,
    val skyHigh: Color,
    val onSky: Color,
    val onSkySecondary: Color,
    /** The comet: its head (cream), its tail (amber to ember). */
    val head: Color,
    val amber: Color,
    val ember: Color,
    /** The main action's fill (the comet's amber) and the ink on it. */
    val action: Color,
    val onAction: Color,
    /** The person's computers. */
    val plum: Color,
    val plumSoft: Color,
)

val DarkColors = DdmColors(
    page = Color(0xFF070A1E),
    card = Color(0xFF0F1435),
    cardPressed = Color(0xFF19205066),
    raised = Color(0xFF151B44),
    divider = Color(0xFF242B58),
    text = Color(0xFFF3F1EC),
    textSecondary = Color(0xFFA9AEDB),
    accent = Color(0xFF60CDFF),
    onAccent = Color(0xFF04203A),
    accentSoft = Color(0x2960CDFF),
    good = Color(0xFF5FD49A),
    warn = Color(0xFFFFCE5C),
    bad = Color(0xFFFF7B7B),
    track = Color(0xFF222A5C),
    navBar = Color(0xF20D1236),
    dark = true,
    sky = Color(0xFF111842),
    skyHigh = Color(0xFF1E2A66),
    onSky = Color(0xFFFFF7E6),
    onSkySecondary = Color(0xFFC4C8E8),
    head = Color(0xFFFFF7E6),
    amber = Color(0xFFFFB23E),
    ember = Color(0xFFFF6A45),
    action = Color(0xFFFFB23E),
    onAction = Color(0xFF141A45),
    plum = Color(0xFFF28AC8),
    plumSoft = Color(0x2EF28AC8),
)

val LightColors = DdmColors(
    page = Color(0xFFF4F5FB),
    card = Color(0xFFFFFFFF),
    cardPressed = Color(0xFFE9EBF6),
    raised = Color(0xFFFFFFFF),
    divider = Color(0xFFDDE0EE),
    text = Color(0xFF141A45),
    textSecondary = Color(0xFF575E89),
    accent = Color(0xFF0067C0),
    onAccent = Color(0xFFFFFFFF),
    accentSoft = Color(0x1A0067C0),
    good = Color(0xFF16804A),
    warn = Color(0xFF8F5B00),
    bad = Color(0xFFC42B1C),
    track = Color(0xFFE3E6F3),
    navBar = Color(0xF5111842),
    dark = false,
    sky = Color(0xFF111842),
    skyHigh = Color(0xFF27357A),
    onSky = Color(0xFFFFF7E6),
    onSkySecondary = Color(0xFFC4C8E8),
    head = Color(0xFFFFF7E6),
    amber = Color(0xFFF59E1B),
    ember = Color(0xFFF2553A),
    action = Color(0xFFFFB23E),
    onAction = Color(0xFF141A45),
    plum = Color(0xFFA8327F),
    plumSoft = Color(0x1AA8327F),
)

val LocalDdmColors = staticCompositionLocalOf { DarkColors }

/** Rows a little closer together (Settings → Appearance → Compact rows); never under 48 dp to touch. */
val LocalCompact = staticCompositionLocalOf { false }

/**
 * [base] with accent [a] (Settings → Appearance): each ink checked against its theme's card (4.5:1
 * or more for text), its soft tint as the theme's own.
 */
fun withAccent(base: DdmColors, a: Accent): DdmColors {
    val (ink, on) = when (a) {
        Accent.BLUE -> return base
        Accent.AMBER -> if (base.dark) Color(0xFFFFB23E) to Color(0xFF141A45) else Color(0xFF9A5B00) to Color.White
        Accent.PLUM -> if (base.dark) Color(0xFFF28AC8) to Color(0xFF2A0A20) else Color(0xFFA8327F) to Color.White
        Accent.GREEN -> if (base.dark) Color(0xFF5FD49A) to Color(0xFF04281A) else Color(0xFF137544) to Color.White
        Accent.EMBER -> if (base.dark) Color(0xFFFF8A6B) to Color(0xFF2A0A04) else Color(0xFFB83A20) to Color.White
    }
    return base.copy(accent = ink, onAccent = on, accentSoft = ink.copy(alpha = if (base.dark) 0.16f else 0.10f))
}

/** The app's colours, wherever a composable needs them. */
object Ddm {
    val colors: DdmColors @Composable get() = LocalDdmColors.current

    /** Figures that change while read (speeds, sizes, percentages): every digit the same width. */
    val figures: TextStyle @Composable get() = MaterialTheme.typography.bodySmall.copy(fontFeatureSettings = "tnum")
}

/** The night band's ground: high night at the top to deep night below. */
fun DdmColors.skyBrush(): Brush = Brush.verticalGradient(listOf(skyHigh, sky))

/** The comet's tail along a bar: transparent ember to amber to the cream head. */
fun DdmColors.cometBrush(startX: Float, endX: Float): Brush =
    Brush.horizontalGradient(listOf(ember.copy(alpha = 0.55f), amber, head), startX = startX, endX = endX)

/** A card's corner. */
val CardShape = RoundedCornerShape(22.dp)

/**
 * The marquee's voice: the phone's own condensed face, bold (the weight is in the face, so the
 * styles using it ask for no other), for screen titles and the figures that matter (a speed, a
 * count). Everything else reads in the phone's regular face.
 */
val Condensed: FontFamily = FontFamily(Typeface.create("sans-serif-condensed", Typeface.BOLD))

private fun typography(c: DdmColors) = Typography(
    // A screen's large title.
    displaySmall = TextStyle(fontFamily = Condensed, fontSize = 36.sp, lineHeight = 40.sp, letterSpacing = 0.2.sp, color = c.text),
    // The Now panel's speed.
    headlineLarge = TextStyle(fontFamily = Condensed, fontSize = 40.sp, lineHeight = 44.sp, fontFeatureSettings = "tnum", color = c.text),
    headlineMedium = TextStyle(fontFamily = Condensed, fontSize = 30.sp, lineHeight = 34.sp, color = c.text),
    headlineSmall = TextStyle(fontFamily = Condensed, fontSize = 25.sp, lineHeight = 30.sp, color = c.text),
    titleLarge = TextStyle(fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold, color = c.text),
    titleMedium = TextStyle(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, color = c.text),
    titleSmall = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium, color = c.text),
    bodyLarge = TextStyle(fontSize = 16.sp, lineHeight = 23.sp, color = c.text),
    bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 20.sp, color = c.text),
    bodySmall = TextStyle(fontSize = 13.sp, lineHeight = 18.sp, color = c.textSecondary),
    labelLarge = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold),
    labelMedium = TextStyle(fontSize = 13.sp, lineHeight = 17.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.2.sp),
    labelSmall = TextStyle(fontSize = 12.sp, lineHeight = 15.sp, fontWeight = FontWeight.Medium, letterSpacing = 0.2.sp),
)

@Composable
fun DdmTheme(
    choice: ThemeChoice = ThemeChoice.SYSTEM,
    accent: Accent = Accent.BLUE,
    motion: Motion = Motion.SYSTEM,
    compact: Boolean = false,
    content: @Composable () -> Unit,
) {
    val dark = when (choice) {
        ThemeChoice.SYSTEM -> isSystemInDarkTheme()
        ThemeChoice.LIGHT -> false
        ThemeChoice.DARK -> true
    }
    val c = withAccent(if (dark) DarkColors else LightColors, accent)
    // Motion: as Android's "Remove animations" says (null), or as Settings → Appearance says.
    val reduced = when (motion) {
        Motion.SYSTEM -> null
        Motion.REDUCED -> true
        Motion.FULL -> false
    }
    val scheme = if (dark) {
        darkColorScheme(
            primary = c.accent, onPrimary = c.onAccent, primaryContainer = c.accentSoft, onPrimaryContainer = c.accent,
            secondary = c.amber, onSecondary = c.onAction, tertiary = c.plum, background = c.page, onBackground = c.text,
            surface = c.card, onSurface = c.text, surfaceVariant = c.raised, onSurfaceVariant = c.textSecondary,
            surfaceContainer = c.card, surfaceContainerHigh = c.raised, surfaceContainerHighest = c.raised,
            surfaceContainerLow = c.card, outline = c.divider, outlineVariant = c.divider, error = c.bad,
        )
    } else {
        lightColorScheme(
            primary = c.accent, onPrimary = c.onAccent, primaryContainer = c.accentSoft, onPrimaryContainer = c.accent,
            secondary = c.amber, onSecondary = c.onAction, tertiary = c.plum, background = c.page, onBackground = c.text,
            surface = c.card, onSurface = c.text, surfaceVariant = c.page, onSurfaceVariant = c.textSecondary,
            surfaceContainer = c.card, surfaceContainerHigh = c.card, surfaceContainerHighest = c.card,
            surfaceContainerLow = c.card, outline = c.divider, outlineVariant = c.divider, error = c.bad,
        )
    }
    CompositionLocalProvider(
        LocalDdmColors provides c,
        LocalCompact provides compact,
        ke.co.kavangi.dannex.ui.oneui.LocalReducedMotion provides reduced,
    ) {
        MaterialTheme(
            colorScheme = scheme,
            typography = typography(c),
            shapes = Shapes(
                extraSmall = RoundedCornerShape(10.dp),
                small = RoundedCornerShape(14.dp),
                medium = RoundedCornerShape(18.dp),
                large = CardShape,
                extraLarge = RoundedCornerShape(30.dp),
            ),
        ) {
            // Icons and text outside a Surface take the page's text colour, not black.
            CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides c.text, content = content)
        }
    }
}
