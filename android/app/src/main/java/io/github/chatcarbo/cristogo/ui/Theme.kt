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

private val Light = lightColorScheme(
    primary = Navy,
    onPrimary = Color.White,
    secondary = Teal,
    onSecondary = Color.White,
    tertiary = Orange,
    onTertiary = Color.Black,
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
