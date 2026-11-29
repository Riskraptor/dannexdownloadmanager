package com.example.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp

private val DarkColorScheme = darkColorScheme(
    primary = DdmDarkPrimary,
    onPrimary = DdmDarkOnPrimary,
    primaryContainer = DdmDarkPrimaryContainer,
    onPrimaryContainer = DdmDarkOnPrimaryContainer,
    secondary = DdmDarkSecondary,
    onSecondary = DdmDarkOnSecondary,
    secondaryContainer = DdmDarkSecondaryContainer,
    onSecondaryContainer = DdmDarkOnSecondaryContainer,
    tertiary = DdmDarkTertiary,
    onTertiary = DdmDarkOnTertiary,
    tertiaryContainer = DdmDarkTertiaryContainer,
    onTertiaryContainer = DdmDarkOnTertiaryContainer,
    background = DdmDarkBackground,
    onBackground = DdmDarkOnBackground,
    surface = DdmDarkSurface,
    onSurface = DdmDarkOnSurface,
    surfaceVariant = DdmDarkSurfaceVariant,
    onSurfaceVariant = DdmDarkOnSurfaceVariant,
    surfaceContainerLowest = DdmDarkSurfaceContainerLowest,
    surfaceContainerLow = DdmDarkSurfaceContainerLow,
    surfaceContainer = DdmDarkSurfaceContainer,
    surfaceContainerHigh = DdmDarkSurfaceContainerHigh,
    surfaceContainerHighest = DdmDarkSurfaceContainerHighest,
    outline = DdmDarkOutline,
    outlineVariant = DdmDarkOutlineVariant,
    error = DdmDarkError,
    onError = DdmDarkOnError,
    errorContainer = DdmDarkErrorContainer,
    onErrorContainer = DdmDarkOnErrorContainer
)

private val LightColorScheme = lightColorScheme(
    primary = DdmLightPrimary,
    onPrimary = DdmLightOnPrimary,
    primaryContainer = DdmLightPrimaryContainer,
    onPrimaryContainer = DdmLightOnPrimaryContainer,
    secondary = DdmLightSecondary,
    onSecondary = DdmLightOnSecondary,
    secondaryContainer = DdmLightSecondaryContainer,
    onSecondaryContainer = DdmLightOnSecondaryContainer,
    tertiary = DdmLightTertiary,
    onTertiary = DdmLightOnTertiary,
    tertiaryContainer = DdmLightTertiaryContainer,
    onTertiaryContainer = DdmLightOnTertiaryContainer,
    background = DdmLightBackground,
    onBackground = DdmLightOnBackground,
    surface = DdmLightSurface,
    onSurface = DdmLightOnSurface,
    surfaceVariant = DdmLightSurfaceVariant,
    onSurfaceVariant = DdmLightOnSurfaceVariant,
    surfaceContainerLowest = DdmLightSurfaceContainerLowest,
    surfaceContainerLow = DdmLightSurfaceContainerLow,
    surfaceContainer = DdmLightSurfaceContainer,
    surfaceContainerHigh = DdmLightSurfaceContainerHigh,
    surfaceContainerHighest = DdmLightSurfaceContainerHighest,
    outline = DdmLightOutline,
    outlineVariant = DdmLightOutlineVariant,
    error = DdmLightError,
    onError = DdmLightOnError,
    errorContainer = DdmLightErrorContainer,
    onErrorContainer = DdmLightOnErrorContainer
)

val DdmShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(12.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(22.dp),
    extraLarge = RoundedCornerShape(28.dp)
)

enum class ThemePreference {
    SYSTEM,
    LIGHT,
    DARK
}

@Composable
fun DannexTheme(
    themePreference: ThemePreference = ThemePreference.SYSTEM,
    content: @Composable () -> Unit
) {
    val darkTheme = when (themePreference) {
        ThemePreference.SYSTEM -> isSystemInDarkTheme()
        ThemePreference.LIGHT -> false
        ThemePreference.DARK -> true
    }

    // DDM intentionally uses its signature brand palette instead of OS dynamic color.
    val colorScheme = if (darkTheme) DarkColorScheme else LightColorScheme

    MaterialTheme(
        colorScheme = colorScheme,
        typography = DdmTypography,
        shapes = DdmShapes,
        content = content
    )
}
