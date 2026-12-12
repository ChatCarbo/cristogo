@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)

package io.github.chatcarbo.cristogo.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.LocationOn
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.chatcarbo.cristogo.AvoidCandidate
import io.github.chatcarbo.cristogo.PlannerState
import io.github.chatcarbo.cristogo.PlannerViewModel
import io.github.chatcarbo.cristogo.core.LegInfo
import io.github.chatcarbo.cristogo.core.LegType
import io.github.chatcarbo.cristogo.core.LineInfo
import io.github.chatcarbo.cristogo.core.PlanInfo

private fun transfersLabel(n: UInt): String = when (n.toInt()) {
    0 -> "Direct"
    1 -> "1 correspondance"
    else -> "$n correspondances"
}

// ------------------------------------------------------------------ résultats

@Composable
fun ColumnScope.ResultsSheet(s: PlannerState, vm: PlannerViewModel) {
    Text(
        "${endpointName(s.from)} → ${endpointName(s.to)}",
        fontSize = 18.sp,
        fontWeight = FontWeight.Bold,
        color = Navy,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
    Row(Modifier.padding(vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
        SmallChip("−15", false) { vm.shiftTime(-15) }
        SmallChip(s.minutes?.let { "Départ ${formatTime(it.toUInt())}" } ?: "Maintenant", s.minutes != null) { vm.resetTime() }
        SmallChip("+15", false) { vm.shiftTime(15) }
        SmallChip(if (s.avoidCount > 0) "Éviter · ${s.avoidCount}" else "Éviter", s.avoidCount > 0) { vm.open(io.github.chatcarbo.cristogo.Screen.SETTINGS) }
    }
    s.error?.let { Text(it, color = MaterialTheme.colorScheme.error, fontSize = 13.sp) }
    when {
        s.searching -> Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator(color = Teal) }
        s.plans.isEmpty() && s.error == null -> Hint("Aucun trajet trouvé avec ces critères.", Modifier.padding(vertical = 12.dp))
    }
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        itemsIndexed(s.plans) { i, plan -> PlanCard(plan, s.lines, best = i == 0) { vm.select(i) } }
    }
    Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(CristoIcons.Edit, null, tint = Navy, modifier = Modifier.size(20.dp))
        Spacer(Modifier.width(8.dp))
        Text("Composez le trajet vous-même", fontSize = 14.sp, color = Ink, modifier = Modifier.weight(1f))
        OutlinedButton(onClick = vm::startComposer) { Text("Composer") }
    }
}

@Composable
private fun SmallChip(text: String, active: Boolean, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(18.dp),
        color = if (active) Orange else Mist,
    ) {
        Text(text, fontSize = 13.sp, fontWeight = FontWeight.Medium, color = Ink, modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
    }
}

@Composable
private fun PlanCard(plan: PlanInfo, lines: Map<UInt, LineInfo>, best: Boolean, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(16.dp),
        color = Color.White,
        modifier = Modifier.fillMaxWidth().border(if (best) 2.dp else 1.dp, if (best) Teal else Hairline, RoundedCornerShape(16.dp)),
    ) {
        Column(Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("${formatTime(plan.depart)} → ${formatTime(plan.arrive)}", fontSize = 18.sp, fontWeight = FontWeight.Bold, color = Ink, modifier = Modifier.weight(1f))
                Text(formatDuration((plan.arrive - plan.depart).toInt()), fontSize = 18.sp, fontWeight = FontWeight.Bold, color = if (best) Teal else Ink)
            }
            PlanBar(plan, lines)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                rideLines(plan, lines).forEach { LineBadge(it) }
                Text(transfersLabel(plan.transfers), fontSize = 13.sp, color = Muted, modifier = Modifier.align(Alignment.CenterVertically))
            }
        }
    }
}

// ------------------------------------------------------------------ détail

@Composable
fun ColumnScope.DetailSheet(s: PlannerState, vm: PlannerViewModel) {
    val plan = s.selectedPlan ?: return
    Row(verticalAlignment = Alignment.Bottom) {
        Text(formatDuration((plan.arrive - plan.depart).toInt()), fontSize = 26.sp, fontWeight = FontWeight.Bold, color = Navy)
        Spacer(Modifier.width(10.dp))
        Text("${formatTime(plan.depart)} → ${formatTime(plan.arrive)} · ${transfersLabel(plan.transfers).lowercase()}", fontSize = 14.sp, color = Muted, modifier = Modifier.padding(bottom = 4.dp))
    }
    Spacer(Modifier.height(12.dp))
    LazyColumn(Modifier.weight(1f)) {
        itemsIndexed(plan.legs) { i, leg -> LegStep(leg, i, s, vm) }
        item { ArrivalStep(plan, vm) }
    }
}

@Composable
private fun LegStep(leg: LegInfo, index: Int, s: PlannerState, vm: PlannerViewModel) {
    val line = leg.line?.let(s.lines::get)
    val from = vm.station(leg.fromStation)
    val to = vm.station(leg.toStation)
    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min)) {
        Text(formatTime(leg.depart), fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink, modifier = Modifier.width(50.dp).padding(top = 1.dp))
        Column(Modifier.width(16.dp).fillMaxHeight(), horizontalAlignment = Alignment.CenterHorizontally) {
            if (leg.kind == LegType.RIDE && line != null) {
                Box(Modifier.padding(top = 3.dp).size(14.dp).background(lineColor(line), CircleShape))
                Box(Modifier.width(6.dp).weight(1f).background(lineColor(line), RoundedCornerShape(3.dp)))
            } else {
                Box(Modifier.padding(top = 4.dp).size(12.dp).border(3.dp, if (index == 0) Teal else Ink, CircleShape))
                Box(Modifier.width(2.dp).weight(1f).background(Hairline))
            }
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f).padding(bottom = 16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            when (leg.kind) {
                LegType.RIDE -> {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(from?.name ?: "", fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Ink, modifier = Modifier.weight(1f, fill = false))
                        Spacer(Modifier.width(8.dp))
                        line?.let { LineBadge(it) }
                    }
                    val direction = vm.station(leg.direction)?.name
                    Hint(listOfNotNull(direction?.let { "Direction $it" }, "${leg.stops} arrêt${if (leg.stops > 1u) "s" else ""}", formatDuration((leg.arrive - leg.depart).toInt())).joinToString(" · "))
                    if (line?.replacement == true) Hint("Bus de remplacement")
                    if (to != null && !to.navigo) NavigoBadge()
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        StepButton("Modifier ce tronçon") { vm.editFromLeg(index) }
                        line?.let { l -> StepButton("Éviter ${badgeText(l)}") { vm.avoidLineAndReplan(l.idx) } }
                    }
                }
                LegType.WALK -> {
                    Text(from?.name ?: PlannerViewModel.HERE_LABEL, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Icon(CristoIcons.Walk, null, tint = Muted, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(4.dp))
                        Hint("Marcher ${formatDuration((leg.arrive - leg.depart).toInt())}" + (to?.let { " jusqu'à ${it.name}" } ?: ""))
                    }
                }
                LegType.TRANSFER -> {
                    Text(from?.name ?: "", fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                    Hint("Correspondance ${formatDuration((leg.arrive - leg.depart).toInt())}")
                }
            }
        }
    }
}

@Composable
private fun ArrivalStep(plan: PlanInfo, vm: PlannerViewModel) {
    val last = plan.legs.lastOrNull()
    val name = vm.station(last?.toStation)?.name ?: endpointName(vm.state.value.to)
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 12.dp)) {
        Text(formatTime(plan.arrive), fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink, modifier = Modifier.width(50.dp))
        Box(Modifier.width(16.dp), contentAlignment = Alignment.Center) { Box(Modifier.size(14.dp).background(Orange, RoundedCornerShape(4.dp))) }
        Spacer(Modifier.width(12.dp))
        Text(name, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Ink)
    }
}

@Composable
private fun StepButton(text: String, onClick: () -> Unit) {
    OutlinedButton(
        onClick = onClick,
        shape = RoundedCornerShape(10.dp),
        contentPadding = ButtonDefaults.TextButtonContentPadding,
        modifier = Modifier.heightIn(min = 36.dp),
    ) {
        Text(text, fontSize = 13.sp, color = Navy, maxLines = 1)
    }
}

// ------------------------------------------------------------------ composition manuelle

@Composable
fun ColumnScope.ComposerSheet(s: PlannerState, vm: PlannerViewModel) {
    val c = s.composer ?: return
    Text("Composer le trajet", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Navy)
    Hint(listOfNotNull(c.target?.let { "Vers ${it.name}" }, "Tronçons verrouillés : ${c.legs.count { it.kind == LegType.RIDE }}").joinToString(" · "))
    s.error?.let { Text(it, color = MaterialTheme.colorScheme.error, fontSize = 13.sp) }
    Spacer(Modifier.height(8.dp))
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        // Tronçons déjà choisis.
        itemsIndexed(c.legs) { i, leg ->
            val line = leg.line?.let(s.lines::get)
            Row(
                Modifier.fillMaxWidth().background(Mist, RoundedCornerShape(14.dp)).padding(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("${i + 1}", fontWeight = FontWeight.Bold, color = Muted, modifier = Modifier.width(22.dp))
                if (line != null) LineBadge(line) else Icon(CristoIcons.Walk, null, tint = Muted, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(10.dp))
                Column(Modifier.weight(1f)) {
                    Text("${vm.station(leg.fromStation)?.name ?: ""} → ${vm.station(leg.toStation)?.name ?: ""}", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                    Hint("${formatTime(leg.depart)} → ${formatTime(leg.arrive)}")
                }
            }
        }
        // Étape en cours.
        item {
            Column(
                Modifier.fillMaxWidth().border(2.dp, Orange, RoundedCornerShape(14.dp)).padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                val chosen = c.chosen
                if (chosen == null) {
                    Text("Depuis ${c.station.name} · ${formatTime(c.time.toUInt())}", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Ink)
                    Hint("Choisissez la ligne à prendre")
                    if (c.loading) CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp, color = Teal)
                    if (!c.loading && c.departures.isEmpty()) Hint("Aucun départ dans les deux heures.")
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        s.lines[chosen.line]?.let { LineBadge(it) }
                        Spacer(Modifier.width(8.dp))
                        Text("vers ${vm.station(chosen.direction)?.name ?: "?"}", fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Ink, modifier = Modifier.weight(1f))
                        TextButton(onClick = vm::composerCancelChoice) { Text("Changer") }
                    }
                    Hint("Où descendez-vous ?")
                }
            }
        }
        val chosen = c.chosen
        if (chosen == null) {
            items(c.departures) { d ->
                val line = s.lines[d.line]
                OptionRow(onClick = { vm.composerChoose(d) }) {
                    line?.let { LineBadge(it) }
                    Spacer(Modifier.width(10.dp))
                    Text("vers ${vm.station(d.direction)?.name ?: "?"}", fontSize = 14.sp, color = Ink, modifier = Modifier.weight(1f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(formatTime(d.depart), fontSize = 15.sp, fontWeight = FontWeight.Bold, color = Teal)
                }
            }
            if (c.walks.isNotEmpty()) {
                item { Hint("Ou marcher jusqu'à…", Modifier.padding(top = 4.dp)) }
                items(c.walks) { w ->
                    OptionRow(onClick = { vm.composerWalk(w) }) {
                        Icon(CristoIcons.Walk, null, tint = Muted, modifier = Modifier.size(20.dp))
                        Spacer(Modifier.width(10.dp))
                        Text(vm.station(w.station)?.name ?: "?", fontSize = 14.sp, color = Ink, modifier = Modifier.weight(1f))
                        Text("${w.minutes} min", fontSize = 14.sp, color = Muted)
                    }
                }
            }
        } else {
            items(c.stops) { st ->
                val station = vm.station(st.station)
                val isTarget = c.target?.idx == st.station
                OptionRow(onClick = { vm.composerAlight(st) }, highlight = isTarget) {
                    Text(station?.name ?: "?", fontSize = 14.sp, fontWeight = if (isTarget) FontWeight.Bold else FontWeight.Normal, color = Ink, modifier = Modifier.weight(1f))
                    if (station != null && !station.navigo) {
                        NavigoBadge()
                        Spacer(Modifier.width(6.dp))
                    }
                    Text(formatTime(st.arrive), fontSize = 14.sp, color = Muted)
                }
            }
        }
    }
    Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (c.legs.isNotEmpty()) {
            OutlinedButton(onClick = vm::composerUndo, modifier = Modifier.weight(1f)) { Text("Annuler", maxLines = 1) }
        }
        OutlinedButton(onClick = vm::composerComplete, enabled = c.target != null, modifier = Modifier.weight(1.4f)) { Text("Compléter auto", maxLines = 1) }
        Button(
            onClick = vm::composerFinish,
            enabled = c.legs.isNotEmpty(),
            colors = ButtonDefaults.buttonColors(containerColor = Teal),
            modifier = Modifier.weight(1f),
        ) { Text("Valider", maxLines = 1) }
    }
}

@Composable
private fun OptionRow(onClick: () -> Unit, highlight: Boolean = false, content: @Composable () -> Unit) {
    Surface(onClick = onClick, shape = RoundedCornerShape(12.dp), color = if (highlight) TealSoft else Mist) {
        Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            content()
        }
    }
}

// ------------------------------------------------------------------ réglages

@Composable
fun ColumnScope.SettingsSheet(s: PlannerState, vm: PlannerViewModel) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        SectionTitle("À éviter", Modifier.weight(1f))
        Button(onClick = vm::closeSettings, colors = ButtonDefaults.buttonColors(containerColor = Teal)) { Text("Terminé") }
    }
    LazyColumn(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        item {
            Hint("Modes de transport")
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                MODE_NAMES.forEachIndexed { i, name ->
                    val mode = i.toUInt()
                    FilterChip(selected = mode in s.avoidModes, onClick = { vm.toggleMode(mode) }, label = { Text(name) })
                }
            }
        }
        item {
            OutlinedTextField(
                value = s.avoidQuery,
                onValueChange = vm::searchAvoid,
                singleLine = true,
                label = { Text("Ajouter une ligne ou une gare") },
                placeholder = { Text("13, RER B, Châtelet…") },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        items(s.avoidCandidates) { cand ->
            when (cand) {
                is AvoidCandidate.Line -> OptionRow(onClick = { vm.toggleLine(cand.line.idx); vm.searchAvoid("") }) {
                    LineBadge(cand.line)
                    Spacer(Modifier.width(10.dp))
                    Text(cand.line.longName, fontSize = 14.sp, color = Ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                }
                is AvoidCandidate.Station -> OptionRow(onClick = { vm.toggleStation(cand.station.idx); vm.searchAvoid("") }) {
                    Icon(Icons.Filled.LocationOn, null, tint = Muted)
                    Spacer(Modifier.width(10.dp))
                    Text(cand.station.name, fontSize = 14.sp, color = Ink)
                }
            }
        }
        if (s.avoidLines.isNotEmpty() || s.avoidStations.isNotEmpty()) {
            item { Hint("Évités (touchez pour retirer)", Modifier.padding(top = 6.dp)) }
            item {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    s.avoidLines.mapNotNull { s.lines[it] }.forEach { l ->
                        FilterChip(selected = true, onClick = { vm.toggleLine(l.idx) }, label = { Text("${badgeText(l)} ✕") })
                    }
                    s.avoidStations.forEach { idx ->
                        FilterChip(selected = true, onClick = { vm.toggleStation(idx) }, label = { Text("${vm.station(idx)?.name ?: "?"} ✕") })
                    }
                }
            }
        }
        item {
            HorizontalDivider(color = Mist, modifier = Modifier.padding(vertical = 8.dp))
            Hint("Données horaires : Île-de-France Mobilités, licence ouverte Etalab" + (s.dataVersion?.let { " · version $it" } ?: ""))
            Hint("Fond de carte : OpenFreeMap, © contributeurs OpenStreetMap")
            Hint("Aucune statistique, aucun compte : favoris et réglages restent sur ce téléphone.")
        }
    }
}
