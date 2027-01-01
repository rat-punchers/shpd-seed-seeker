// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui.theme

import androidx.activity.ComponentActivity
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

// The green used over item artwork always sits on a dark scrim.
val SpdUpgrade = Color(0xFF83FC64)

internal val LightColors = lightColorScheme(
    primary = Color(0xFF125331),
    onPrimary = Color(0xFFF3FFED),
    primaryContainer = Color(0xFFA9F3C7),
    onPrimaryContainer = Color(0xFF00391F),
    inversePrimary = Color(0xFF98EDA2),
    secondary = Color(0xFF476456),
    onSecondary = Color.White,
    secondaryContainer = Color(0xFFCDEADC),
    onSecondaryContainer = Color(0xFF18382B),
    tertiary = Color(0xFF705400),
    onTertiary = Color.White,
    tertiaryContainer = Color(0xFFFFE293),
    onTertiaryContainer = Color(0xFF433100),
    background = Color(0xFFF8FAF7),
    onBackground = Color(0xFF191D1A),
    surface = Color(0xFFF8FAF7),
    onSurface = Color(0xFF191D1A),
    surfaceVariant = Color(0xFFDFE5DF),
    onSurfaceVariant = Color(0xFF424B45),
    surfaceContainerLowest = Color.White,
    surfaceContainerLow = Color(0xFFF0F4EF),
    surfaceContainer = Color(0xFFEBF0EB),
    surfaceContainerHigh = Color(0xFFE4EAE5),
    surfaceContainerHighest = Color(0xFFDDE4DE),
    surfaceTint = Color(0xFF125331),
    inverseSurface = Color(0xFF2D322F),
    inverseOnSurface = Color(0xFFF0F4EF),
    outline = Color(0xFF727B75),
    outlineVariant = Color(0xFFBFC9C1),
)

internal val DarkColors = darkColorScheme(
    primary = Color(0xFF98EDA2),
    onPrimary = Color(0xFF102918),
    primaryContainer = Color(0xFF005231),
    onPrimaryContainer = Color(0xFFA9F3C7),
    inversePrimary = Color(0xFF125331),
    secondary = Color(0xFFB1CEBF),
    onSecondary = Color(0xFF18382B),
    secondaryContainer = Color(0xFF304C3F),
    onSecondaryContainer = Color(0xFFCDEADC),
    tertiary = Color(0xFFE4C362),
    onTertiary = Color(0xFF3C2E00),
    tertiaryContainer = Color(0xFF564300),
    onTertiaryContainer = Color(0xFFFFE293),
    background = Color(0xFF101412),
    onBackground = Color(0xFFE1E6E2),
    surface = Color(0xFF101412),
    onSurface = Color(0xFFE1E6E2),
    surfaceVariant = Color(0xFF3F4942),
    onSurfaceVariant = Color(0xFFC0CAC2),
    surfaceContainerLowest = Color(0xFF0B0F0C),
    surfaceContainerLow = Color(0xFF181D19),
    surfaceContainer = Color(0xFF1D221F),
    surfaceContainerHigh = Color(0xFF272D29),
    surfaceContainerHighest = Color(0xFF333834),
    surfaceTint = Color(0xFF98EDA2),
    inverseSurface = Color(0xFFE1E6E2),
    inverseOnSurface = Color(0xFF2D322F),
    outline = Color(0xFF8A948C),
    outlineVariant = Color(0xFF414A43),
)

// Secret rooms and resin donors use violet in both modes.
val SpdSecret: Color
    @Composable get() = if (isSystemInDarkTheme()) Color(0xFFD6B9FF) else Color(0xFF6435A0)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SeedSeekerTheme(content: @Composable () -> Unit) {
    MaterialExpressiveTheme(
        colorScheme = if (isSystemInDarkTheme()) DarkColors else LightColors,
        motionScheme = MotionScheme.standard(),
        content = content,
    )
}

/** AndroidX chooses the system icon tones and legacy navigation scrim for each mode. */
internal fun ComponentActivity.enableSeedSeekerBars() = enableEdgeToEdge()
