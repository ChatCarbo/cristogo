package io.github.chatcarbo.cristogo.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/**
 * Quelques icônes au trait (24 × 24) absentes du jeu d'icônes de base, pour
 * éviter la dépendance « material-icons-extended » (plusieurs Mo).
 */
object CristoIcons {
    private fun stroke(name: String, vararg paths: String, filled: Boolean = false): ImageVector {
        val b = ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f)
        for (d in paths) {
            b.addPath(
                pathData = addPathNodes(d),
                fill = if (filled) SolidColor(Color.Black) else null,
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
        return b.build()
    }

    private const val STAR = "M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1-4.4-4.3 6.1-.9z"

    val StarOutline: ImageVector by lazy { stroke("StarOutline", STAR) }
    val Locate: ImageVector by lazy {
        stroke("Locate", "M12 5a7 7 0 1 0 0 14a7 7 0 1 0 0-14z", "M12 2v3M12 19v3M2 12h3M19 12h3", "M12 10.5a1.5 1.5 0 1 0 0 3a1.5 1.5 0 1 0 0-3z")
    }
    val Swap: ImageVector by lazy { stroke("Swap", "M7 4v16M7 4L3 8M7 4l4 4M17 20V4M17 20l-4-4M17 20l4-4") }
    val Walk: ImageVector by lazy {
        stroke("Walk", "M13 2.5a1.5 1.5 0 1 0 0 3a1.5 1.5 0 1 0 0-3z", "M10 21l2-6 3 3v3M8 12l3-4 4 3 3 1")
    }
    val Tune: ImageVector by lazy {
        stroke("Tune", "M4 7h10M18 7h2M4 17h4M12 17h8", "M16 5a2 2 0 1 0 0 4a2 2 0 1 0 0-4z", "M10 15a2 2 0 1 0 0 4a2 2 0 1 0 0-4z")
    }
    val Edit: ImageVector by lazy { stroke("Edit", "M4 20l4-1 11-11-3-3L5 16l-1 4z") }
}
