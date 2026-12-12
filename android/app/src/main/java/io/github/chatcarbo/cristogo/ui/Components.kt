package io.github.chatcarbo.cristogo.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.chatcarbo.cristogo.R
import io.github.chatcarbo.cristogo.core.LegType
import io.github.chatcarbo.cristogo.core.LineInfo
import io.github.chatcarbo.cristogo.core.PlanInfo

/** Le « C » du logo, en couleurs. */
@Composable
fun LogoMark(size: Dp, modifier: Modifier = Modifier, description: String? = null) {
    Image(
        painter = painterResource(R.drawable.logo_mark),
        contentDescription = description,
        modifier = modifier.height(size).width(size * 234f / 256f),
    )
}

/** Pastille de ligne aux couleurs officielles : ronde pour métro et tram, sinon rectangle. */
@Composable
fun LineBadge(l: LineInfo, large: Boolean = false) {
    val text = badgeText(l)
    val round = (l.mode == 0u || l.mode == 3u) && text.length <= 3
    val h = if (large) 28.dp else 22.dp
    val shape = if (round) CircleShape else RoundedCornerShape(5.dp)
    Box(
        Modifier
            .heightIn(min = h)
            .then(if (round) Modifier.size(h) else Modifier)
            .background(lineColor(l), shape)
            .padding(horizontal = if (round) 0.dp else 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text,
            color = lineTextColor(l),
            fontWeight = FontWeight.Bold,
            fontSize = if (large) 14.sp else 12.sp,
            maxLines = 1,
        )
    }
}

@Composable
fun NavigoBadge() {
    Box(
        Modifier
            .border(1.5.dp, Orange, RoundedCornerShape(6.dp))
            .padding(horizontal = 6.dp, vertical = 2.dp),
    ) {
        Text("Hors forfait Navigo", color = Color(0xFF9A5B00), fontSize = 12.sp, fontWeight = FontWeight.SemiBold)
    }
}

/** Panneau du bas posé sur la carte. `fraction` null = hauteur du contenu. */
@Composable
fun BoxScope.Sheet(fraction: Float?, content: @Composable ColumnScope.() -> Unit) {
    Surface(
        shape = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
        color = MaterialTheme.colorScheme.surface,
        shadowElevation = 12.dp,
        modifier = Modifier
            .align(Alignment.BottomCenter)
            .fillMaxWidth()
            .then(if (fraction != null) Modifier.fillMaxHeight(fraction) else Modifier),
    ) {
        Column(Modifier.navigationBarsPadding().padding(horizontal = 20.dp)) {
            Box(
                Modifier
                    .padding(top = 10.dp, bottom = 8.dp)
                    .align(Alignment.CenterHorizontally)
                    .size(width = 40.dp, height = 4.dp)
                    .background(Hairline, RoundedCornerShape(2.dp)),
            )
            content()
        }
    }
}

/** Bouton rond flottant sur la carte. */
@Composable
fun FloatingRound(description: String, onClick: () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(
        onClick = onClick,
        shape = CircleShape,
        color = Color.White,
        shadowElevation = 6.dp,
        modifier = modifier.size(48.dp).semantics { contentDescription = description },
    ) {
        Box(contentAlignment = Alignment.Center) { content() }
    }
}

/** Frise proportionnelle d'un trajet : marche en pointillés, véhicules à la couleur de la ligne. */
@Composable
fun PlanBar(plan: PlanInfo, lines: Map<UInt, LineInfo>, modifier: Modifier = Modifier) {
    val total = (plan.arrive - plan.depart).toFloat().coerceAtLeast(1f)
    Row(modifier.fillMaxWidth().height(8.dp), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
        plan.legs.forEach { leg ->
            val w = ((leg.arrive - leg.depart).toFloat() / total).coerceAtLeast(0.04f)
            val line = leg.line?.let(lines::get)
            if (leg.kind == LegType.RIDE && line != null) {
                Box(Modifier.weight(w).fillMaxHeight().background(lineColor(line), RoundedCornerShape(4.dp)))
            } else {
                Canvas(Modifier.weight(w).fillMaxHeight()) {
                    drawLine(
                        Color(0xFF9AA8BC),
                        Offset(0f, size.height / 2),
                        Offset(size.width, size.height / 2),
                        strokeWidth = 3.dp.toPx(),
                        cap = StrokeCap.Round,
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(1f, 6.dp.toPx())),
                    )
                }
            }
        }
    }
}

@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier = modifier, fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Navy)
}

@Composable
fun Hint(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier = modifier, fontSize = 13.sp, color = MaterialTheme.colorScheme.onSurfaceVariant)
}
