@file:OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)

package io.github.chatcarbo.cristogo.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.LocationOn
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.chatcarbo.cristogo.Endpoint
import io.github.chatcarbo.cristogo.FavPlace
import io.github.chatcarbo.cristogo.FavTrip
import io.github.chatcarbo.cristogo.Field
import io.github.chatcarbo.cristogo.PlannerState
import io.github.chatcarbo.cristogo.PlannerViewModel
import io.github.chatcarbo.cristogo.Screen
import io.github.chatcarbo.cristogo.core.LegType
import io.github.chatcarbo.cristogo.core.LineInfo
import io.github.chatcarbo.cristogo.core.PlanInfo
import io.github.chatcarbo.cristogo.core.StationInfo

private val LOCATION_PERMISSIONS = arrayOf(
    Manifest.permission.ACCESS_FINE_LOCATION,
    Manifest.permission.ACCESS_COARSE_LOCATION,
)

/** Hauteur du panneau du bas, en part de l'écran, selon l'écran affiché. */
private fun sheetFraction(screen: Screen): Float? = when (screen) {
    Screen.HOME -> null
    Screen.SEARCH -> 1f
    Screen.RESULTS -> 0.58f
    Screen.DETAIL -> 0.64f
    Screen.COMPOSER -> 0.72f
    Screen.SETTINGS -> 0.86f
}

@Composable
fun CristoApp(vm: PlannerViewModel = viewModel()) {
    val s by vm.state.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { res ->
        vm.onLocationPermission(res.values.any { it })
    }
    val askLocation = {
        if (LOCATION_PERMISSIONS.any { ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED }) {
            vm.onLocationPermission(true)
        } else {
            launcher.launch(LOCATION_PERMISSIONS)
        }
    }
    LaunchedEffect(Unit) {
        // Aucune demande au lancement : on utilise la position seulement si elle a déjà été accordée.
        if (LOCATION_PERMISSIONS.any { ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED }) {
            vm.onLocationPermission(true)
        }
    }
    BackHandler(enabled = s.screen != Screen.HOME) { vm.back() }

    when {
        s.loading -> Splash { CircularProgressIndicator(color = Teal) }
        s.noData -> Splash {
            Text("Données absentes : cette version a été compilée sans paquet horaires.", Modifier.padding(24.dp))
        }
        else -> BoxWithConstraints(Modifier.fillMaxSize()) {
            val fraction = sheetFraction(s.screen)
            val density = LocalDensity.current
            val sheetPx = with(density) { (maxHeight * (fraction ?: 0.4f)).roundToPx() }
            val mapPlan = when (s.screen) {
                Screen.RESULTS, Screen.DETAIL -> s.selectedPlan
                Screen.COMPOSER -> s.composer?.legs?.takeIf { it.isNotEmpty() }?.let { legs ->
                    PlanInfo(legs.first().depart, legs.last().arrive, 0u, legs)
                }
                else -> null
            }
            MapPane(mapPlan, s.lines, s.location, sheetPx, Modifier.fillMaxSize())

            when (s.screen) {
                Screen.HOME -> {
                    HomeOverlay(s, vm, askLocation, Modifier.align(Alignment.TopCenter))
                    Sheet(null) { HomeSheet(s, vm, askLocation) }
                }
                Screen.SEARCH -> SearchScreen(s, vm)
                Screen.RESULTS -> {
                    MapTopButtons(vm, star = false, Modifier.align(Alignment.TopCenter))
                    Sheet(fraction) { ResultsSheet(s, vm) }
                }
                Screen.DETAIL -> {
                    MapTopButtons(vm, star = vm.currentTrip() != null, Modifier.align(Alignment.TopCenter), starred = vm.currentTrip() in s.trips)
                    Sheet(fraction) { DetailSheet(s, vm) }
                }
                Screen.COMPOSER -> {
                    MapTopButtons(vm, star = false, Modifier.align(Alignment.TopCenter))
                    Sheet(fraction) { ComposerSheet(s, vm) }
                }
                Screen.SETTINGS -> {
                    MapTopButtons(vm, star = false, Modifier.align(Alignment.TopCenter))
                    Sheet(fraction) { SettingsSheet(s, vm) }
                }
            }
        }
    }
}

@Composable
private fun Splash(content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxSize().background(Color.White),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        LogoMark(72.dp)
        Spacer(Modifier.height(16.dp))
        Text("CristoGo", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Navy)
        Spacer(Modifier.height(24.dp))
        content()
    }
}

/** Retour (et étoile du trajet) flottants sur la carte. */
@Composable
private fun MapTopButtons(vm: PlannerViewModel, star: Boolean, modifier: Modifier, starred: Boolean = false) {
    Row(modifier.fillMaxWidth().statusBarsPadding().padding(16.dp)) {
        FloatingRound("Retour", { vm.back() }) {
            Icon(Icons.AutoMirrored.Filled.ArrowBack, null, tint = Navy)
        }
        Spacer(Modifier.weight(1f))
        if (star) {
            FloatingRound(if (starred) "Retirer des favoris" else "Enregistrer en favori", { vm.toggleCurrentTrip() }) {
                Icon(if (starred) Icons.Filled.Star else CristoIcons.StarOutline, null, tint = Orange)
            }
        }
    }
}

// ------------------------------------------------------------------ accueil

@Composable
private fun HomeOverlay(s: PlannerState, vm: PlannerViewModel, askLocation: () -> Unit, modifier: Modifier) {
    Column(modifier.fillMaxWidth().statusBarsPadding().padding(16.dp)) {
        Surface(
            onClick = { vm.startSearch() },
            shape = RoundedCornerShape(28.dp),
            color = Color.White,
            shadowElevation = 8.dp,
            modifier = Modifier.fillMaxWidth().height(56.dp),
        ) {
            Row(Modifier.padding(start = 8.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(42.dp).background(Mist, CircleShape), contentAlignment = Alignment.Center) {
                    LogoMark(25.dp, description = "CristoGo")
                }
                Spacer(Modifier.width(12.dp))
                Text("Où allez-vous ?", fontSize = 16.sp, color = Muted, modifier = Modifier.weight(1f))
                IconButton(onClick = { vm.open(Screen.SETTINGS) }) {
                    Icon(CristoIcons.Tune, "Réglages et éléments évités", tint = Navy)
                }
            }
        }
        if (s.places.isNotEmpty()) {
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                s.places.take(4).forEach { p ->
                    Surface(
                        onClick = { vm.station(p.station)?.let(vm::goTo) },
                        shape = RoundedCornerShape(18.dp),
                        color = Color.White,
                        shadowElevation = 3.dp,
                    ) {
                        Row(Modifier.height(36.dp).padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Icon(if (p.label == "Maison") Icons.Filled.Home else Icons.Filled.Star, null, tint = Teal, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(p.label, fontSize = 13.sp, color = Ink, maxLines = 1)
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(12.dp))
        FloatingRound("Me localiser", askLocation, Modifier.align(Alignment.End)) {
            Icon(CristoIcons.Locate, null, tint = Teal)
        }
    }
}

@Composable
private fun HomeSheet(s: PlannerState, vm: PlannerViewModel, askLocation: () -> Unit) {
    LazyColumn(Modifier.heightIn(max = 380.dp).padding(bottom = 12.dp)) {
        if (s.trips.isNotEmpty()) {
            item { SectionTitle("Trajets favoris", Modifier.padding(bottom = 6.dp)) }
            items(s.trips) { t -> TripRow(t, vm) }
            item { Spacer(Modifier.height(14.dp)) }
        }
        item {
            Row(verticalAlignment = Alignment.Bottom) {
                SectionTitle("Autour de vous", Modifier.weight(1f))
                if (s.locating) CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp, color = Teal)
            }
            Spacer(Modifier.height(6.dp))
        }
        when {
            !s.hasLocationPermission -> item {
                Column(Modifier.padding(vertical = 8.dp)) {
                    Text("Activez la localisation pour voir les prochains départs autour de vous. Elle ne sert qu'écran ouvert et ne quitte pas le téléphone.", fontSize = 14.sp, color = Ink)
                    Spacer(Modifier.height(10.dp))
                    Button(onClick = askLocation) { Text("Activer la localisation") }
                }
            }
            s.location == null -> item { Hint("Recherche de votre position…", Modifier.padding(vertical = 12.dp)) }
            s.nearby.isEmpty() -> item { Hint("Aucun départ dans l'heure et demie autour de vous.", Modifier.padding(vertical = 12.dp)) }
            else -> items(s.nearby) { n ->
                val line = s.lines[n.line]
                Row(
                    Modifier.fillMaxWidth().clickable { vm.goTo(n.station) }.padding(vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    line?.let { LineBadge(it, large = true) }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(n.station.name, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Ink, maxLines = 1)
                        Text("vers ${vm.station(n.direction)?.name ?: "?"} · ${formatDistance(n.distanceM)}", fontSize = 13.sp, color = Muted, maxLines = 1)
                    }
                    Text(formatWait(vm.minutesUntil(n.depart), n.depart.toUInt()), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Teal)
                }
                HorizontalDivider(color = Mist)
            }
        }
        if (s.hasLocationPermission && s.nearby.isNotEmpty()) {
            item { Hint("Horaires théoriques", Modifier.padding(top = 8.dp)) }
        }
    }
}

@Composable
private fun TripRow(t: FavTrip, vm: PlannerViewModel) {
    val from = t.from?.let { vm.station(it)?.name } ?: PlannerViewModel.HERE_LABEL
    val to = vm.station(t.to)?.name ?: "?"
    Row(
        Modifier.fillMaxWidth().clickable { vm.openTrip(t) }.padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Filled.Star, null, tint = Orange, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(10.dp))
        Text("$from → $to", fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Ink, modifier = Modifier.weight(1f), maxLines = 1)
        TextButton(onClick = { vm.removeTrip(t) }) { Text("Retirer", color = Muted, fontSize = 13.sp) }
    }
}

// ------------------------------------------------------------------ recherche

@Composable
private fun SearchScreen(s: PlannerState, vm: PlannerViewModel) {
    var favDialog by remember { mutableStateOf<StationInfo?>(null) }
    Surface(color = Color.White, modifier = Modifier.fillMaxSize()) {
        Column(Modifier.statusBarsPadding().imePadding().padding(horizontal = 16.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
                IconButton(onClick = { vm.back() }) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Retour", tint = Navy) }
                LogoMark(26.dp)
                Spacer(Modifier.width(8.dp))
                Text("Itinéraire", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Navy)
            }
            Surface(shape = RoundedCornerShape(18.dp), color = Color.White, shadowElevation = 4.dp) {
                Row(Modifier.padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Box(Modifier.size(10.dp).background(Teal, CircleShape))
                        Box(Modifier.size(width = 2.dp, height = 28.dp).background(Hairline))
                        Box(Modifier.size(11.dp).background(Orange, RoundedCornerShape(3.dp)))
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        EndpointField("Départ", s.fromText, s.editing == Field.FROM, { vm.focus(Field.FROM) }) { vm.edit(Field.FROM, it) }
                        HorizontalDivider(color = Mist)
                        EndpointField("Arrivée", s.toText, s.editing == Field.TO, { vm.focus(Field.TO) }) { vm.edit(Field.TO, it) }
                    }
                    IconButton(onClick = vm::swap) { Icon(CristoIcons.Swap, "Inverser départ et arrivée", tint = Navy) }
                }
            }
            s.error?.let { Text(it, color = MaterialTheme.colorScheme.error, fontSize = 13.sp, modifier = Modifier.padding(top = 8.dp)) }
            Row(Modifier.padding(vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                AssistChip(onClick = vm::startComposer, label = { Text("Composer moi-même") })
                AssistChip(onClick = { vm.open(Screen.SETTINGS) }, label = { Text(if (s.avoidCount > 0) "Éviter (${s.avoidCount})" else "Éviter…") })
            }
            LazyColumn(Modifier.fillMaxWidth()) {
                if (s.editing != null && s.location != null) {
                    item {
                        Row(
                            Modifier.fillMaxWidth().clickable { vm.chooseHere(s.editing) }.padding(vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(CristoIcons.Locate, null, tint = Teal)
                            Spacer(Modifier.width(12.dp))
                            Text(PlannerViewModel.HERE_LABEL, fontWeight = FontWeight.SemiBold, color = Ink)
                        }
                        HorizontalDivider(color = Mist)
                    }
                }
                if (s.suggestions.isEmpty()) {
                    items(s.places) { p -> PlaceRow(p, vm) }
                }
                items(s.suggestions, key = { it.idx.toLong() }) { st ->
                    SuggestionRow(st, s.lines, starred = vm.isFavorite(st.idx), onStar = { favDialog = st }) { vm.choose(st) }
                    HorizontalDivider(color = Mist)
                }
            }
        }
    }
    favDialog?.let { st -> FavoriteDialog(st, onDismiss = { favDialog = null }) { label -> vm.addPlace(label, st.idx); favDialog = null } }
}

@Composable
private fun EndpointField(label: String, text: String, focused: Boolean, onFocus: () -> Unit, onChange: (String) -> Unit) {
    val focus = remember { FocusRequester() }
    LaunchedEffect(focused) { if (focused) focus.requestFocus() }
    Column(Modifier.padding(vertical = 6.dp)) {
        Text(label, fontSize = 12.sp, color = Muted)
        BasicTextField(
            value = text,
            onValueChange = onChange,
            singleLine = true,
            textStyle = TextStyle(fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = Ink),
            cursorBrush = SolidColor(Teal),
            decorationBox = { inner ->
                if (text.isEmpty()) Text("Gare, station, arrêt…", fontSize = 16.sp, color = Muted)
                inner()
            },
            modifier = Modifier.fillMaxWidth().padding(vertical = 2.dp).focusRequester(focus).onFocusChanged { if (it.isFocused && !focused) onFocus() },
        )
    }
}

@Composable
private fun PlaceRow(p: FavPlace, vm: PlannerViewModel) {
    Row(
        Modifier.fillMaxWidth().clickable { vm.station(p.station)?.let(vm::choose) }.padding(vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(if (p.label == "Maison") Icons.Filled.Home else Icons.Filled.Star, null, tint = Teal)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(p.label, fontWeight = FontWeight.SemiBold, color = Ink)
            vm.station(p.station)?.let { Hint(it.name) }
        }
        TextButton(onClick = { vm.removePlace(p) }) { Text("Retirer", color = Muted, fontSize = 13.sp) }
    }
    HorizontalDivider(color = Mist)
}

@Composable
fun SuggestionRow(st: StationInfo, lines: Map<UInt, LineInfo>, starred: Boolean, onStar: (() -> Unit)?, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Filled.LocationOn, null, tint = Muted)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(st.name, fontWeight = FontWeight.SemiBold, color = Ink)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.padding(top = 4.dp)) {
                st.lines.mapNotNull { lines[it] }.filter { it.mode != 4u }.take(8).forEach { LineBadge(it) }
                val bus = st.lines.count { lines[it]?.mode == 4u }
                if (bus > 0) Hint("+ $bus bus")
                if (!st.navigo) NavigoBadge()
            }
        }
        if (onStar != null) {
            IconButton(onClick = onStar) {
                Icon(if (starred) Icons.Filled.Star else CristoIcons.StarOutline, if (starred) "Favori" else "Ajouter aux favoris", tint = Orange)
            }
        }
    }
}

@Composable
private fun FavoriteDialog(st: StationInfo, onDismiss: () -> Unit, onSave: (String) -> Unit) {
    var label by remember { mutableStateOf(st.name) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Ajouter aux favoris") },
        text = {
            Column {
                Hint(st.name)
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    AssistChip(onClick = { label = "Maison" }, label = { Text("Maison") })
                    AssistChip(onClick = { label = "Travail" }, label = { Text("Travail") })
                }
                OutlinedTextField(value = label, onValueChange = { label = it }, singleLine = true, label = { Text("Nom") })
            }
        },
        confirmButton = { TextButton(onClick = { if (label.isNotBlank()) onSave(label.trim()) }) { Text("Enregistrer") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Annuler") } },
    )
}

/** Libellé d'une extrémité pour les en-têtes. */
fun endpointName(e: Endpoint?): String = when (e) {
    null -> "?"
    Endpoint.Here -> PlannerViewModel.HERE_LABEL
    is Endpoint.At -> e.station.name
}

/** Lignes utilisées par un trajet, dans l'ordre. */
fun rideLines(plan: PlanInfo, lines: Map<UInt, LineInfo>): List<LineInfo> =
    plan.legs.filter { it.kind == LegType.RIDE }.mapNotNull { it.line?.let(lines::get) }
