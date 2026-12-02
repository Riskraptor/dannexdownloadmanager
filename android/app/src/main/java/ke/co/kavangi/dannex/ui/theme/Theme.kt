package ke.co.kavangi.dannex.ui.theme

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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import ke.co.kavangi.dannex.data.ThemeChoice

/**
 * DDM's own colours in One UI's way of laying them out: a near-black (dark) or soft grey
 * (light) page, rounded cards a step above it, one accent: DDM's blue (#60CDFF on dark, #0078D4
 * on light), never the phone's dynamic colours. Dark surfaces carry the Comet's night blue.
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
    val accent: Color,
    val onAccent: Color,
    val accentSoft: Color,
    val good: Color,
    val warn: Color,
    val bad: Color,
    val track: Color,
    val navBar: Color,
    val dark: Boolean,
)

val DarkColors = DdmColors(
    page = Color(0xFF020309),
    card = Color(0xFF15182A),
    cardPressed = Color(0xFF1E2238),
    raised = Color(0xFF1C2036),
    divider = Color(0xFF272B45),
    text = Color(0xFFF2F4FA),
    textSecondary = Color(0xFFA3ABC7),
    accent = Color(0xFF60CDFF),
    onAccent = Color(0xFF00213A),
    accentSoft = Color(0x2960CDFF),
    good = Color(0xFF6CCB5F),
    warn = Color(0xFFFFC24B),
    bad = Color(0xFFFF7A7A),
    track = Color(0xFF2A2F4C),
    navBar = Color(0xE61B1E33),
    dark = true,
)

val LightColors = DdmColors(
    page = Color(0xFFF2F3F7),
    card = Color(0xFFFFFFFF),
    cardPressed = Color(0xFFE9ECF3),
    raised = Color(0xFFFFFFFF),
    divider = Color(0xFFE3E6EE),
    text = Color(0xFF10131F),
    textSecondary = Color(0xFF5B6380),
    accent = Color(0xFF0078D4),
    onAccent = Color(0xFFFFFFFF),
    accentSoft = Color(0x1F0078D4),
    good = Color(0xFF107C10),
    warn = Color(0xFF9A6700),
    bad = Color(0xFFC42B1C),
    track = Color(0xFFDCE1EC),
    navBar = Color(0xEBFFFFFF),
    dark = false,
)

val LocalDdmColors = staticCompositionLocalOf { DarkColors }

/** The app's colours, wherever a composable needs them. */
object Ddm {
    val colors: DdmColors @Composable get() = LocalDdmColors.current
}

/** One UI's card corner. */
val CardShape = RoundedCornerShape(26.dp)

private fun typography(c: DdmColors) = Typography(
    // The expanded title of a screen (One UI's large title).
    displaySmall = TextStyle(fontSize = 34.sp, lineHeight = 40.sp, fontWeight = FontWeight.Bold, color = c.text),
    headlineSmall = TextStyle(fontSize = 24.sp, lineHeight = 30.sp, fontWeight = FontWeight.Bold, color = c.text),
    titleLarge = TextStyle(fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.Bold, color = c.text),
    titleMedium = TextStyle(fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, color = c.text),
    titleSmall = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, color = c.text),
    bodyLarge = TextStyle(fontSize = 16.sp, lineHeight = 22.sp, color = c.text),
    bodyMedium = TextStyle(fontSize = 14.sp, lineHeight = 19.sp, color = c.text),
    bodySmall = TextStyle(fontSize = 13.sp, lineHeight = 17.sp, color = c.textSecondary),
    labelLarge = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold),
    labelMedium = TextStyle(fontSize = 13.sp, lineHeight = 16.sp, fontWeight = FontWeight.SemiBold),
    labelSmall = TextStyle(fontSize = 12.sp, lineHeight = 15.sp, fontWeight = FontWeight.Medium),
)

@Composable
fun DdmTheme(choice: ThemeChoice = ThemeChoice.SYSTEM, content: @Composable () -> Unit) {
    val dark = when (choice) {
        ThemeChoice.SYSTEM -> isSystemInDarkTheme()
        ThemeChoice.LIGHT -> false
        ThemeChoice.DARK -> true
    }
    val c = if (dark) DarkColors else LightColors
    val scheme = if (dark) {
        darkColorScheme(
            primary = c.accent, onPrimary = c.onAccent, primaryContainer = c.accentSoft, onPrimaryContainer = c.accent,
            secondary = c.accent, onSecondary = c.onAccent, background = c.page, onBackground = c.text,
            surface = c.card, onSurface = c.text, surfaceVariant = c.raised, onSurfaceVariant = c.textSecondary,
            surfaceContainer = c.card, surfaceContainerHigh = c.raised, surfaceContainerHighest = c.raised,
            surfaceContainerLow = c.card, outline = c.divider, outlineVariant = c.divider, error = c.bad,
        )
    } else {
        lightColorScheme(
            primary = c.accent, onPrimary = c.onAccent, primaryContainer = c.accentSoft, onPrimaryContainer = c.accent,
            secondary = c.accent, onSecondary = c.onAccent, background = c.page, onBackground = c.text,
            surface = c.card, onSurface = c.text, surfaceVariant = c.page, onSurfaceVariant = c.textSecondary,
            surfaceContainer = c.card, surfaceContainerHigh = c.card, surfaceContainerHighest = c.card,
            surfaceContainerLow = c.card, outline = c.divider, outlineVariant = c.divider, error = c.bad,
        )
    }
    CompositionLocalProvider(LocalDdmColors provides c) {
        MaterialTheme(
            colorScheme = scheme,
            typography = typography(c),
            shapes = Shapes(
                extraSmall = RoundedCornerShape(10.dp),
                small = RoundedCornerShape(14.dp),
                medium = RoundedCornerShape(20.dp),
                large = CardShape,
                extraLarge = RoundedCornerShape(30.dp),
            ),
        ) {
            // Icons and text outside a Surface take the page's text colour, not black.
            CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides c.text, content = content)
        }
    }
}
