package io.github.chatcarbo.cristogo.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** Couleurs du logo. */
val Navy = Color(0xFF1E3A66)
val Teal = Color(0xFF13897E)
val Orange = Color(0xFFE9A23B)

/** Encre, texte secondaire, fonds clairs (maquette B « Carte d'abord »). */
val Ink = Color(0xFF14223A)
val Muted = Color(0xFF5A6780)
val Mist = Color(0xFFEEF3F8)
val Hairline = Color(0xFFDCE2EA)
val TealSoft = Color(0xFFE1F2EF)

private val Light = lightColorScheme(
    primary = Navy,
    onPrimary = Color.White,
    secondary = Teal,
    onSecondary = Color.White,
    tertiary = Orange,
    onTertiary = Color.Black,
    background = Color.White,
    surface = Color.White,
    onSurface = Ink,
    onSurfaceVariant = Muted,
    surfaceVariant = Mist,
    outline = Hairline,
    secondaryContainer = TealSoft,
    onSecondaryContainer = Color(0xFF0E6B62),
)

private val Dark = darkColorScheme(
    primary = Color(0xFF9DB8E6),
    onPrimary = Color(0xFF0B1F3F),
    secondary = Color(0xFF6FD3C6),
    tertiary = Orange,
)

@Composable
fun CristoGoTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = if (isSystemInDarkTheme()) Dark else Light, content = content)
}
