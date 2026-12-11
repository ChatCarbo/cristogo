@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)

package io.github.chatcarbo.cristogo.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.chatcarbo.cristogo.Field
import io.github.chatcarbo.cristogo.PlannerState
import io.github.chatcarbo.cristogo.PlannerViewModel
import io.github.chatcarbo.cristogo.core.LegInfo
import io.github.chatcarbo.cristogo.core.LegType
import io.github.chatcarbo.cristogo.core.LineInfo
import io.github.chatcarbo.cristogo.core.PlanInfo
import io.github.chatcarbo.cristogo.core.StationInfo

@Composable
fun PlannerScreen(vm: PlannerViewModel = viewModel()) {
    val s by vm.state.collectAsStateWithLifecycle()
    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding()) {
        Header()
        when {
            s.loading -> Centered { CircularProgressIndicator() }
            s.noData -> Centered {
                Text(
                    "Données absentes : cette version a été compilée sans paquet horaires.",
                    Modifier.padding(24.dp),
                )
            }
            else -> {
                MapPane(
                    plan = s.plans.getOrNull(s.selected),
                    lines = s.lines,
                    modifier = Modifier.fillMaxWidth().weight(if (s.editing == null) 0.42f else 0.2f),
                )
                Panel(s, vm, Modifier.weight(0.58f))
            }
        }
    }
}

@Composable
private fun Header() {
    Row(
        Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.primary).padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("CristoGo", color = MaterialTheme.colorScheme.onPrimary, fontWeight = FontWeight.Bold, fontSize = 20.sp)
    }
}

@Composable
private fun Centered(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { content() }
}

@Composable
private fun Panel(s: PlannerState, vm: PlannerViewModel, modifier: Modifier) {
    Column(modifier.padding(horizontal = 12.dp)) {
        Spacer(Modifier.height(8.dp))
        StationField("Départ", s.fromText, s.from) { vm.edit(Field.FROM, it) }
        Spacer(Modifier.height(4.dp))
        StationField("Arrivée", s.toText, s.to) { vm.edit(Field.TO, it) }

        if (s.editing != null && s.suggestions.isNotEmpty()) {
            LazyColumn(Modifier.fillMaxWidth()) {
                items(s.suggestions, key = { it.idx.toLong() }) { st ->
                    SuggestionRow(st, s.lines) { vm.choose(st) }
                    HorizontalDivider()
                }
            }
            return@Column
        }

        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = vm::swap) { Text("⇅ Inverser") }
            Spacer(Modifier.weight(1f))
            TextButton(onClick = { vm.shiftTime(-15) }) { Text("−15") }
            TextButton(onClick = vm::resetTime) {
                Text(s.minutes?.let { "Départ ${formatTime(it.toUInt())}" } ?: "Maintenant")
            }
            TextButton(onClick = { vm.shiftTime(15) }) { Text("+15") }
        }

        Text("Éviter", style = MaterialTheme.typography.labelMedium)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            MODE_NAMES.forEachIndexed { i, name ->
                val mode = i.toUInt()
                FilterChip(
                    selected = mode in s.avoidModes,
                    onClick = { vm.toggleMode(mode) },
                    label = { Text(name) },
                )
            }
        }

        s.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(vertical = 6.dp)) }
        if (s.searching) {
            Centered { CircularProgressIndicator() }
        } else if (s.from != null && s.to != null && s.plans.isEmpty() && s.error == null) {
            Text("Aucun trajet trouvé avec ces critères.", Modifier.padding(vertical = 12.dp))
        }

        LazyColumn(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 6.dp)) {
            itemsIndexed(s.plans) { i, plan ->
                PlanCard(plan, s.lines, selected = i == s.selected, vm = vm) { vm.select(i) }
            }
        }
    }
}

@Composable
private fun StationField(label: String, text: String, chosen: StationInfo?, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = text,
        onValueChange = onChange,
        label = { Text(label) },
        singleLine = true,
        supportingText = if (chosen != null && !chosen.navigo) {
            { Text("Hors forfait Navigo", color = MaterialTheme.colorScheme.tertiary) }
        } else {
            null
        },
        modifier = Modifier.fillMaxWidth(),
    )
}

@Composable
private fun SuggestionRow(st: StationInfo, lines: Map<UInt, LineInfo>, onClick: () -> Unit) {
    Column(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 8.dp)) {
        Text(st.name, fontWeight = FontWeight.Medium)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            st.lines.mapNotNull { lines[it] }.filter { it.mode != 4u }.take(10).forEach { LineBadge(it) }
            val bus = st.lines.count { lines[it]?.mode == 4u }
            if (bus > 0) Text("+ $bus bus", style = MaterialTheme.typography.labelSmall)
            if (!st.navigo) Text("hors forfait Navigo", color = MaterialTheme.colorScheme.tertiary, style = MaterialTheme.typography.labelSmall)
        }
    }
}

@Composable
fun LineBadge(l: LineInfo) {
    Box(
        Modifier.background(lineColor(l), RoundedCornerShape(4.dp)).padding(horizontal = 6.dp, vertical = 1.dp),
    ) {
        Text(l.shortName, color = lineTextColor(l), fontWeight = FontWeight.Bold, fontSize = 13.sp)
    }
}

@Composable
private fun PlanCard(plan: PlanInfo, lines: Map<UInt, LineInfo>, selected: Boolean, vm: PlannerViewModel, onClick: () -> Unit) {
    Card(
        onClick = onClick,
        colors = CardDefaults.cardColors(
            containerColor = if (selected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceVariant,
        ),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("${formatTime(plan.depart)} → ${formatTime(plan.arrive)}", fontWeight = FontWeight.Bold)
                Spacer(Modifier.width(8.dp))
                Text(formatDuration((plan.arrive - plan.depart).toInt()))
                Spacer(Modifier.weight(1f))
                Text(
                    when (plan.transfers.toInt()) {
                        0 -> "direct"
                        1 -> "1 changement"
                        else -> "${plan.transfers} changements"
                    },
                    style = MaterialTheme.typography.labelMedium,
                )
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.padding(top = 4.dp)) {
                plan.legs.filter { it.kind == LegType.RIDE }.mapNotNull { it.line?.let(lines::get) }.forEach { LineBadge(it) }
            }
            if (selected) {
                Spacer(Modifier.height(8.dp))
                plan.legs.forEach { LegRow(it, lines, vm) }
            }
        }
    }
}

@Composable
private fun LegRow(leg: LegInfo, lines: Map<UInt, LineInfo>, vm: PlannerViewModel) {
    val from = vm.station(leg.fromStation)
    val to = vm.station(leg.toStation)
    val minutes = (leg.arrive - leg.depart).toInt()
    Column(Modifier.padding(vertical = 4.dp)) {
        when (leg.kind) {
            LegType.RIDE -> {
                val line = leg.line?.let(lines::get)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    line?.let { LineBadge(it) }
                    Spacer(Modifier.width(6.dp))
                    Text(
                        listOfNotNull(line?.let(::lineLabel), vm.station(leg.direction)?.let { "direction ${it.name}" }).joinToString(" · "),
                        style = MaterialTheme.typography.bodyMedium,
                    )
                }
                Text("${formatTime(leg.depart)}  ${from?.name ?: ""}")
                Text("${formatTime(leg.arrive)}  ${to?.name ?: ""}  (${leg.stops} arrêts)")
                if (to != null && !to.navigo) {
                    Text("Hors forfait Navigo", color = MaterialTheme.colorScheme.tertiary, style = MaterialTheme.typography.labelSmall)
                }
            }
            LegType.WALK -> Text("À pied, ${formatDuration(minutes)}" + (to?.let { " jusqu'à ${it.name}" } ?: ""), style = MaterialTheme.typography.bodySmall)
            LegType.TRANSFER -> Text("Correspondance, ${formatDuration(minutes)}", style = MaterialTheme.typography.bodySmall)
        }
    }
}
