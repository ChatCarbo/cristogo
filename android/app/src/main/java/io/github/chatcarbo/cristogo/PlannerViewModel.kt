package io.github.chatcarbo.cristogo

import android.annotation.SuppressLint
import android.app.Application
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Build
import android.os.Looper
import androidx.core.content.ContextCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.chatcarbo.cristogo.core.CristoException
import io.github.chatcarbo.cristogo.core.CristoGo
import io.github.chatcarbo.cristogo.core.DepartureInfo
import io.github.chatcarbo.cristogo.core.LatLon
import io.github.chatcarbo.cristogo.core.LegInfo
import io.github.chatcarbo.cristogo.core.LegType
import io.github.chatcarbo.cristogo.core.LineInfo
import io.github.chatcarbo.cristogo.core.PlaceArg
import io.github.chatcarbo.cristogo.core.PlanInfo
import io.github.chatcarbo.cristogo.core.PlanRequest
import io.github.chatcarbo.cristogo.core.StationInfo
import io.github.chatcarbo.cristogo.core.TripStopInfo
import io.github.chatcarbo.cristogo.core.WalkOption
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId

enum class Field { FROM, TO }

enum class Screen { HOME, SEARCH, RESULTS, DETAIL, COMPOSER, SETTINGS }

/** Départ ou arrivée : la position du téléphone ou une gare. */
sealed interface Endpoint {
    data object Here : Endpoint
    data class At(val station: StationInfo) : Endpoint
}

data class GeoPoint(val lat: Double, val lon: Double)

/** Une ligne de « Autour de vous » : prochain départ d'une ligne dans une direction. */
data class NearbyDeparture(
    val station: StationInfo,
    val distanceM: Double,
    val line: UInt,
    val direction: UInt,
    val depart: Int,
)

/** Composition manuelle d'un trajet, tronçon par tronçon. */
data class ComposerState(
    val target: StationInfo?,
    val legs: List<LegInfo>,
    val station: StationInfo,
    /** Heure courante, en minutes depuis minuit du jour du trajet. */
    val time: Int,
    val departures: List<DepartureInfo> = emptyList(),
    val walks: List<WalkOption> = emptyList(),
    /** Départ choisi, en attente du choix de l'arrêt de descente. */
    val chosen: DepartureInfo? = null,
    val stops: List<TripStopInfo> = emptyList(),
    val loading: Boolean = true,
    /** Décalage (0 ou 1440 × n) appliqué aux heures des départs affichés. */
    val base: Int = 0,
)

/** Résultat de la recherche des réglages : une ligne ou une gare à éviter. */
sealed interface AvoidCandidate {
    data class Line(val line: LineInfo) : AvoidCandidate
    data class Station(val station: StationInfo) : AvoidCandidate
}

data class PlannerState(
    val loading: Boolean = true,
    val error: String? = null,
    val noData: Boolean = false,
    val dataVersion: String? = null,
    val lines: Map<UInt, LineInfo> = emptyMap(),
    val screen: Screen = Screen.HOME,
    // Position
    val hasLocationPermission: Boolean = false,
    val location: GeoPoint? = null,
    val locating: Boolean = false,
    val nearby: List<NearbyDeparture> = emptyList(),
    // Recherche
    val from: Endpoint? = null,
    val to: Endpoint? = null,
    val fromText: String = "",
    val toText: String = "",
    val editing: Field? = null,
    val suggestions: List<StationInfo> = emptyList(),
    /** null = maintenant ; sinon minutes depuis minuit. */
    val minutes: Int? = null,
    val plans: List<PlanInfo> = emptyList(),
    val selected: Int = 0,
    val searching: Boolean = false,
    // Préférences
    val avoidModes: Set<UInt> = emptySet(),
    val avoidLines: Set<UInt> = emptySet(),
    val avoidStations: Set<UInt> = emptySet(),
    val places: List<FavPlace> = emptyList(),
    val trips: List<FavTrip> = emptyList(),
    val avoidQuery: String = "",
    val avoidCandidates: List<AvoidCandidate> = emptyList(),
    // Composition manuelle
    val composer: ComposerState? = null,
) {
    val avoidCount: Int get() = avoidModes.size + avoidLines.size + avoidStations.size
    val selectedPlan: PlanInfo? get() = plans.getOrNull(selected)
}

val PARIS: ZoneId = ZoneId.of("Europe/Paris")

class PlannerViewModel(app: Application) : AndroidViewModel(app) {
    private val prefs = Prefs(app)
    private val _state = MutableStateFlow(
        PlannerState(
            avoidModes = prefs.avoidModes,
            avoidLines = prefs.avoidLines,
            avoidStations = prefs.avoidStations,
            places = prefs.places,
            trips = prefs.trips,
        ),
    )
    val state: StateFlow<PlannerState> = _state

    private var core: CristoGo? = null
    private var searchJob: Job? = null
    private var avoidJob: Job? = null
    private var stationCache = HashMap<UInt, StationInfo>()

    init {
        viewModelScope.launch {
            try {
                val c = withContext(Dispatchers.IO) { CristoData.open(getApplication()) }
                core = c
                if (c == null) {
                    _state.update { it.copy(loading = false, noData = true) }
                } else {
                    val (lines, version) = withContext(Dispatchers.IO) { c.lines().associateBy { it.idx } to c.dataVersion() }
                    _state.update { it.copy(loading = false, lines = lines, dataVersion = version) }
                    _state.value.location?.let { refreshNearby(it) }
                }
            } catch (e: Exception) {
                _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
            }
        }
    }

    fun station(idx: UInt?): StationInfo? {
        idx ?: return null
        return stationCache[idx] ?: core?.station(idx)?.also { stationCache[idx] = it }
    }

    // ---------------------------------------------------------------- navigation

    fun open(screen: Screen) = _state.update { it.copy(screen = screen) }

    /** Retour arrière ; renvoie false si l'on est déjà à l'accueil. */
    fun back(): Boolean {
        val s = _state.value
        val target = when (s.screen) {
            Screen.HOME -> return false
            Screen.SEARCH -> Screen.HOME
            Screen.RESULTS -> Screen.HOME
            Screen.DETAIL -> if (s.plans.size > 1) Screen.RESULTS else Screen.HOME
            Screen.COMPOSER -> if (s.plans.isNotEmpty()) Screen.RESULTS else Screen.SEARCH
            Screen.SETTINGS -> if (s.plans.isNotEmpty()) Screen.RESULTS else Screen.HOME
        }
        _state.update { it.copy(screen = target, editing = null, composer = if (target == Screen.COMPOSER) it.composer else null) }
        return true
    }

    fun startSearch(field: Field = Field.TO) {
        _state.update {
            val from = it.from ?: if (it.location != null) Endpoint.Here else null
            it.copy(
                screen = Screen.SEARCH,
                from = from,
                fromText = if (from == Endpoint.Here) HERE_LABEL else it.fromText,
                editing = field,
                suggestions = emptyList(),
            )
        }
    }

    // ---------------------------------------------------------------- position

    fun onLocationPermission(granted: Boolean) {
        _state.update { it.copy(hasLocationPermission = granted) }
        if (granted) refreshLocation()
    }

    @SuppressLint("MissingPermission")
    fun refreshLocation() {
        if (!_state.value.hasLocationPermission) return
        val lm = getApplication<Application>().getSystemService(LocationManager::class.java) ?: return
        val providers = listOf(LocationManager.NETWORK_PROVIDER, LocationManager.GPS_PROVIDER)
            .filter { runCatching { lm.isProviderEnabled(it) }.getOrDefault(false) }
        if (providers.isEmpty()) return
        providers.mapNotNull { runCatching { lm.getLastKnownLocation(it) }.getOrNull() }
            .maxByOrNull { it.time }
            ?.let(::onLocation)
        _state.update { it.copy(locating = true) }
        val provider = providers.first()
        val executor = ContextCompat.getMainExecutor(getApplication())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            lm.getCurrentLocation(provider, null, executor) { loc ->
                _state.update { it.copy(locating = false) }
                loc?.let(::onLocation)
            }
        } else {
            @Suppress("DEPRECATION")
            lm.requestSingleUpdate(
                provider,
                LocationListener { loc ->
                    _state.update { it.copy(locating = false) }
                    onLocation(loc)
                },
                Looper.getMainLooper(),
            )
        }
    }

    private fun onLocation(loc: Location) {
        val p = GeoPoint(loc.latitude, loc.longitude)
        _state.update {
            it.copy(
                location = p,
                from = it.from ?: Endpoint.Here,
                fromText = if (it.from == null) HERE_LABEL else it.fromText,
            )
        }
        refreshNearby(p)
    }

    private fun refreshNearby(p: GeoPoint) {
        val c = core ?: return
        viewModelScope.launch {
            val rows = withContext(Dispatchers.Default) {
                val day = today()
                val now = nowMinutes()
                val seen = HashSet<Pair<UInt, UInt>>()
                c.nearby(p.lat, p.lon, 800.0, 6u).flatMap { n ->
                    val deps = try {
                        c.departures(n.station.idx, day, now.toUInt(), 90u, 1u)
                    } catch (e: CristoException) {
                        emptyList()
                    }
                    deps.map { d -> NearbyDeparture(n.station, n.distanceM, d.line, d.direction, d.depart.toInt()) }
                }
                    .sortedBy { it.distanceM }
                    .filter { seen.add(it.line to it.direction) }
                    .take(12)
                    .sortedBy { it.depart }
            }
            _state.update { it.copy(nearby = rows) }
        }
    }

    // ---------------------------------------------------------------- recherche

    fun edit(field: Field, text: String) {
        _state.update {
            if (field == Field.FROM) it.copy(fromText = text, from = null, editing = field)
            else it.copy(toText = text, to = null, editing = field)
        }
        val c = core ?: return
        searchJob?.cancel()
        searchJob = viewModelScope.launch {
            val hits = withContext(Dispatchers.IO) {
                try { c.search(text, 10u) } catch (e: CristoException) { emptyList() }
            }
            _state.update { it.copy(suggestions = hits) }
        }
    }

    fun focus(field: Field) = _state.update { it.copy(editing = field, suggestions = emptyList()) }

    fun chooseHere(field: Field) = set(field, Endpoint.Here)

    fun choose(s: StationInfo) = set(_state.value.editing ?: Field.TO, Endpoint.At(s))

    private fun set(field: Field, e: Endpoint) {
        val label = when (e) {
            Endpoint.Here -> HERE_LABEL
            is Endpoint.At -> e.station.name
        }
        _state.update {
            val next = if (field == Field.FROM) it.copy(from = e, fromText = label) else it.copy(to = e, toText = label)
            next.copy(
                editing = when {
                    field == Field.FROM && next.to == null -> Field.TO
                    field == Field.TO && next.from == null -> Field.FROM
                    else -> null
                },
                suggestions = emptyList(),
            )
        }
        if (_state.value.from != null && _state.value.to != null) plan()
    }

    /** Aller vers une gare depuis la position actuelle (ou le départ déjà choisi). */
    fun goTo(s: StationInfo) {
        _state.update {
            val from = it.from ?: if (it.location != null) Endpoint.Here else null
            it.copy(from = from, fromText = if (from == Endpoint.Here) HERE_LABEL else it.fromText, to = Endpoint.At(s), toText = s.name)
        }
        if (_state.value.from == null) startSearch(Field.FROM) else plan()
    }

    fun openTrip(t: FavTrip) {
        val to = station(t.to) ?: return
        val from = t.from?.let { station(it) }
        _state.update {
            it.copy(
                from = from?.let { s -> Endpoint.At(s) } ?: Endpoint.Here,
                fromText = from?.name ?: HERE_LABEL,
                to = Endpoint.At(to),
                toText = to.name,
            )
        }
        plan()
    }

    fun swap() {
        _state.update { it.copy(from = it.to, to = it.from, fromText = it.toText, toText = it.fromText) }
        plan()
    }

    fun shiftTime(deltaMinutes: Int) {
        _state.update {
            val base = it.minutes ?: nowMinutes()
            it.copy(minutes = (base + deltaMinutes).coerceIn(0, 1439))
        }
        plan()
    }

    fun resetTime() {
        _state.update { it.copy(minutes = null) }
        plan()
    }

    fun select(i: Int) = _state.update { it.copy(selected = i, screen = Screen.DETAIL) }

    private fun place(e: Endpoint): PlaceArg? = when (e) {
        Endpoint.Here -> _state.value.location?.let { PlaceArg.Point(it.lat, it.lon) }
        is Endpoint.At -> PlaceArg.Station(e.station.idx)
    }

    private fun request(from: PlaceArg, to: PlaceArg, minutes: Int, s: PlannerState) = PlanRequest(
        from = from,
        to = to,
        epochDay = today(),
        minutes = minutes.toUInt(),
        avoidModes = s.avoidModes.toList(),
        avoidLines = s.avoidLines.toList(),
        avoidStations = s.avoidStations.toList(),
    )

    fun plan() {
        val s = _state.value
        val c = core ?: return
        val from = s.from?.let(::place)
        val to = s.to?.let(::place)
        if (from == null || to == null) {
            if (s.from == Endpoint.Here || s.to == Endpoint.Here) {
                _state.update { it.copy(error = "Position inconnue : activez la localisation ou choisissez une gare.") }
            }
            return
        }
        _state.update { it.copy(searching = true, error = null, screen = Screen.RESULTS, editing = null) }
        viewModelScope.launch {
            try {
                val plans = withContext(Dispatchers.Default) { c.plan(request(from, to, s.minutes ?: nowMinutes(), s)) }
                _state.update { it.copy(plans = plans, selected = 0, searching = false) }
            } catch (e: CristoException) {
                _state.update { it.copy(plans = emptyList(), searching = false, error = e.message) }
            }
        }
    }

    // ---------------------------------------------------------------- favoris

    fun isFavorite(station: UInt) = _state.value.places.any { it.station == station }

    fun addPlace(label: String, station: UInt) {
        val places = _state.value.places.filter { it.station != station && it.label != label } + FavPlace(label, station)
        prefs.places = places
        _state.update { it.copy(places = places) }
    }

    fun removePlace(p: FavPlace) {
        val places = _state.value.places - p
        prefs.places = places
        _state.update { it.copy(places = places) }
    }

    fun currentTrip(): FavTrip? {
        val s = _state.value
        val to = (s.to as? Endpoint.At)?.station?.idx ?: return null
        return FavTrip((s.from as? Endpoint.At)?.station?.idx, to)
    }

    fun toggleCurrentTrip() {
        val t = currentTrip() ?: return
        val trips = _state.value.trips.let { if (t in it) it - t else it + t }
        prefs.trips = trips
        _state.update { it.copy(trips = trips) }
    }

    fun removeTrip(t: FavTrip) {
        val trips = _state.value.trips - t
        prefs.trips = trips
        _state.update { it.copy(trips = trips) }
    }

    // ---------------------------------------------------------------- à éviter

    fun toggleMode(mode: UInt) {
        val v = _state.value.avoidModes.let { if (mode in it) it - mode else it + mode }
        prefs.avoidModes = v
        _state.update { it.copy(avoidModes = v) }
        replanIfNeeded()
    }

    fun toggleLine(line: UInt) {
        val v = _state.value.avoidLines.let { if (line in it) it - line else it + line }
        prefs.avoidLines = v
        _state.update { it.copy(avoidLines = v) }
        replanIfNeeded()
    }

    fun toggleStation(station: UInt) {
        val v = _state.value.avoidStations.let { if (station in it) it - station else it + station }
        prefs.avoidStations = v
        _state.update { it.copy(avoidStations = v) }
        replanIfNeeded()
    }

    /** Éviter une ligne depuis le détail d'un trajet, puis recalculer. */
    fun avoidLineAndReplan(line: UInt) {
        if (line !in _state.value.avoidLines) toggleLine(line)
        plan()
    }

    private fun replanIfNeeded() {
        if (_state.value.plans.isNotEmpty() && _state.value.screen != Screen.SETTINGS) plan()
    }

    fun closeSettings() {
        val hadPlans = _state.value.plans.isNotEmpty()
        _state.update { it.copy(avoidQuery = "", avoidCandidates = emptyList()) }
        if (hadPlans) plan() else open(Screen.HOME)
    }

    fun searchAvoid(text: String) {
        _state.update { it.copy(avoidQuery = text) }
        val c = core ?: return
        avoidJob?.cancel()
        avoidJob = viewModelScope.launch {
            val q = text.trim()
            val candidates = withContext<List<AvoidCandidate>>(Dispatchers.Default) {
                if (q.isEmpty()) return@withContext emptyList()
                val lines = _state.value.lines.values
                    .filter { it.shortName.equals(q, true) || (q.length >= 2 && it.shortName.startsWith(q, true)) }
                    .sortedWith(compareBy({ it.mode == 4u }, { !it.shortName.equals(q, true) }, { it.mode }, { it.shortName }))
                    .take(6)
                    .map { AvoidCandidate.Line(it) }
                val stations = try { c.search(q, 6u) } catch (e: CristoException) { emptyList() }
                lines + stations.map { AvoidCandidate.Station(it) }
            }
            _state.update { it.copy(avoidCandidates = candidates) }
        }
    }

    // ---------------------------------------------------------------- composition manuelle

    /** Composer depuis le départ choisi (ou la gare la plus proche de la position). */
    fun startComposer() {
        val s = _state.value
        val start = (s.from as? Endpoint.At)?.station ?: s.nearby.firstOrNull()?.station ?: run {
            _state.update { it.copy(error = "Choisissez une gare de départ pour composer le trajet.") }
            startSearch(Field.FROM)
            return
        }
        openComposer(emptyList(), start, s.minutes ?: nowMinutes())
    }

    /** Reprendre un trajet calculé à partir de l'étape `index` (les étapes précédentes sont gardées). */
    fun editFromLeg(index: Int) {
        val plan = _state.value.selectedPlan ?: return
        val leg = plan.legs.getOrNull(index) ?: return
        val start = station(leg.fromStation) ?: return
        openComposer(plan.legs.take(index), start, leg.depart.toInt())
    }

    private fun openComposer(legs: List<LegInfo>, start: StationInfo, time: Int) {
        val target = (_state.value.to as? Endpoint.At)?.station
        _state.update {
            it.copy(screen = Screen.COMPOSER, composer = ComposerState(target, legs, start, time))
        }
        loadComposerOptions()
    }

    private fun loadComposerOptions() {
        val c = core ?: return
        val comp = _state.value.composer ?: return
        viewModelScope.launch {
            val (day, base) = dayAndBase(comp.time)
            val (deps, walks) = withContext(Dispatchers.Default) {
                val deps = try {
                    c.departures(comp.station.idx, day, (comp.time - base).toUInt(), 120u, 2u)
                        .filter { it.line !in _state.value.avoidLines }
                        .map { it.copy(depart = it.depart + base.toUInt()) }
                } catch (e: CristoException) {
                    emptyList()
                }
                deps to c.walksFrom(comp.station.idx).take(8)
            }
            _state.update { st -> st.copy(composer = st.composer?.copy(departures = deps, walks = walks, loading = false, base = base)) }
        }
    }

    fun composerChoose(dep: DepartureInfo) {
        val c = core ?: return
        val base = _state.value.composer?.base ?: return
        viewModelScope.launch {
            val stops = withContext(Dispatchers.Default) {
                try {
                    c.tripStops(raw(dep, base)).map { it.copy(arrive = it.arrive + base.toUInt()) }
                } catch (e: CristoException) {
                    emptyList()
                }
            }
            _state.update { st -> st.copy(composer = st.composer?.copy(chosen = dep, stops = stops)) }
        }
    }

    fun composerCancelChoice() = _state.update { st -> st.copy(composer = st.composer?.copy(chosen = null, stops = emptyList())) }

    fun composerAlight(stop: TripStopInfo) {
        val c = core ?: return
        val comp = _state.value.composer ?: return
        val dep = comp.chosen ?: return
        viewModelScope.launch {
            val base = comp.base.toUInt()
            val leg = withContext(Dispatchers.Default) {
                try {
                    c.rideLeg(raw(dep, comp.base), stop.pos).let { it.copy(depart = it.depart + base, arrive = it.arrive + base) }
                } catch (e: CristoException) {
                    null
                }
            } ?: return@launch
            val next = station(stop.station) ?: return@launch
            _state.update { st ->
                st.copy(composer = comp.copy(legs = comp.legs + leg, station = next, time = leg.arrive.toInt(), chosen = null, stops = emptyList(), loading = true))
            }
            loadComposerOptions()
        }
    }

    fun composerWalk(w: WalkOption) {
        val comp = _state.value.composer ?: return
        val to = station(w.station) ?: return
        val leg = LegInfo(
            kind = LegType.WALK,
            line = null,
            fromStation = comp.station.idx,
            toStation = to.idx,
            direction = null,
            depart = comp.time.toUInt(),
            arrive = (comp.time + w.minutes.toInt()).toUInt(),
            stops = 0u,
            path = listOf(LatLon(comp.station.lat, comp.station.lon), LatLon(to.lat, to.lon)),
        )
        _state.update { it.copy(composer = comp.copy(legs = comp.legs + leg, station = to, time = leg.arrive.toInt(), loading = true)) }
        loadComposerOptions()
    }

    fun composerUndo() {
        val comp = _state.value.composer ?: return
        val last = comp.legs.lastOrNull() ?: return
        val start = station(last.fromStation) ?: return
        _state.update { it.copy(composer = comp.copy(legs = comp.legs.dropLast(1), station = start, time = last.depart.toInt(), chosen = null, stops = emptyList(), loading = true)) }
        loadComposerOptions()
    }

    /** Compléter automatiquement depuis la gare courante jusqu'à l'arrivée. */
    fun composerComplete() {
        val c = core ?: return
        val comp = _state.value.composer ?: return
        val target = comp.target ?: return
        viewModelScope.launch {
            val s = _state.value
            val rest = withContext(Dispatchers.Default) {
                val (day, base) = dayAndBase(comp.time)
                try {
                    c.plan(
                        request(PlaceArg.Station(comp.station.idx), PlaceArg.Station(target.idx), comp.time - base, s)
                            .copy(epochDay = day),
                    ).firstOrNull()?.legs?.map { it.copy(depart = it.depart + base.toUInt(), arrive = it.arrive + base.toUInt()) }
                } catch (e: CristoException) {
                    null
                }
            }
            if (rest == null) {
                _state.update { it.copy(error = "Pas de suite trouvée depuis ${comp.station.name}.") }
                return@launch
            }
            finish(comp.legs + rest)
        }
    }

    fun composerFinish() {
        val comp = _state.value.composer ?: return
        if (comp.legs.isEmpty()) return
        finish(comp.legs)
    }

    private fun finish(legs: List<LegInfo>) {
        if (legs.isEmpty()) return
        val rides = legs.count { it.kind == LegType.RIDE }
        val plan = PlanInfo(
            depart = legs.first().depart,
            arrive = legs.last().arrive,
            transfers = (rides - 1).coerceAtLeast(0).toUInt(),
            legs = legs,
        )
        _state.update {
            it.copy(plans = listOf(plan) + it.plans, selected = 0, screen = Screen.DETAIL, composer = null, error = null)
        }
    }

    // ---------------------------------------------------------------- heures

    /**
     * Les départs rendus par le cœur sont relatifs au jour interrogé ; dans le
     * composeur, l'heure peut dépasser minuit (≥ 1440) : on interroge alors le
     * lendemain et on décale les heures affichées de `base`.
     */
    private fun dayAndBase(time: Int): Pair<UInt, Int> {
        val extra = (time / 1440).coerceAtLeast(0)
        return (today() + extra.toUInt()) to extra * 1440
    }

    /** Départ dans le repère du jour interrogé, comme le cœur l'a rendu. */
    private fun raw(d: DepartureInfo, base: Int) = d.copy(depart = (d.depart.toInt() - base).toUInt())

    private fun today(): UInt = LocalDate.now(PARIS).toEpochDay().toUInt()

    private fun nowMinutes(): Int = LocalTime.now(PARIS).let { it.hour * 60 + it.minute }

    fun minutesUntil(depart: Int): Int = depart - nowMinutes()

    companion object {
        const val HERE_LABEL = "Ma position"
    }
}
