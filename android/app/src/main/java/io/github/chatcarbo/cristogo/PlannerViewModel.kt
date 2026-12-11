package io.github.chatcarbo.cristogo

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.chatcarbo.cristogo.core.CristoException
import io.github.chatcarbo.cristogo.core.CristoGo
import io.github.chatcarbo.cristogo.core.LineInfo
import io.github.chatcarbo.cristogo.core.PlaceArg
import io.github.chatcarbo.cristogo.core.PlanInfo
import io.github.chatcarbo.cristogo.core.PlanRequest
import io.github.chatcarbo.cristogo.core.StationInfo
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

data class PlannerState(
    val loading: Boolean = true,
    val error: String? = null,
    val noData: Boolean = false,
    val lines: Map<UInt, LineInfo> = emptyMap(),
    val from: StationInfo? = null,
    val to: StationInfo? = null,
    val fromText: String = "",
    val toText: String = "",
    val editing: Field? = null,
    val suggestions: List<StationInfo> = emptyList(),
    /** null = maintenant ; sinon minutes depuis minuit. */
    val minutes: Int? = null,
    val avoidModes: Set<UInt> = emptySet(),
    val plans: List<PlanInfo> = emptyList(),
    val selected: Int = 0,
    val searching: Boolean = false,
)

val PARIS: ZoneId = ZoneId.of("Europe/Paris")

class PlannerViewModel(app: Application) : AndroidViewModel(app) {
    private val _state = MutableStateFlow(PlannerState())
    val state: StateFlow<PlannerState> = _state

    private var core: CristoGo? = null
    private var searchJob: Job? = null

    init {
        viewModelScope.launch {
            try {
                val c = withContext(Dispatchers.IO) { CristoData.open(getApplication()) }
                core = c
                if (c == null) {
                    _state.update { it.copy(loading = false, noData = true) }
                } else {
                    val lines = withContext(Dispatchers.IO) { c.lines().associateBy { it.idx } }
                    _state.update { it.copy(loading = false, lines = lines) }
                }
            } catch (e: Exception) {
                _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
            }
        }
    }

    fun station(idx: UInt?): StationInfo? = idx?.let { core?.station(it) }

    fun edit(field: Field, text: String) {
        _state.update {
            if (field == Field.FROM) it.copy(fromText = text, from = null, editing = field)
            else it.copy(toText = text, to = null, editing = field)
        }
        val c = core ?: return
        searchJob?.cancel()
        searchJob = viewModelScope.launch {
            val hits = withContext(Dispatchers.IO) {
                try { c.search(text, 8u) } catch (e: CristoException) { emptyList() }
            }
            _state.update { it.copy(suggestions = hits) }
        }
    }

    fun choose(s: StationInfo) {
        _state.update {
            when (it.editing) {
                Field.FROM -> it.copy(from = s, fromText = s.name, editing = null, suggestions = emptyList())
                Field.TO -> it.copy(to = s, toText = s.name, editing = null, suggestions = emptyList())
                null -> it
            }
        }
        plan()
    }

    fun swap() {
        _state.update { it.copy(from = it.to, to = it.from, fromText = it.toText, toText = it.fromText) }
        plan()
    }

    fun toggleMode(mode: UInt) {
        _state.update { it.copy(avoidModes = if (mode in it.avoidModes) it.avoidModes - mode else it.avoidModes + mode) }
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

    fun select(i: Int) = _state.update { it.copy(selected = i) }

    private fun nowMinutes(): Int = LocalTime.now(PARIS).let { it.hour * 60 + it.minute }

    fun plan() {
        val s = _state.value
        val c = core ?: return
        val from = s.from ?: return
        val to = s.to ?: return
        _state.update { it.copy(searching = true, error = null) }
        viewModelScope.launch {
            val request = PlanRequest(
                from = PlaceArg.Station(from.idx),
                to = PlaceArg.Station(to.idx),
                epochDay = LocalDate.now(PARIS).toEpochDay().toUInt(),
                minutes = (s.minutes ?: nowMinutes()).toUInt(),
                avoidModes = s.avoidModes.toList(),
            )
            try {
                val plans = withContext(Dispatchers.Default) { c.plan(request) }
                _state.update { it.copy(plans = plans, selected = 0, searching = false) }
            } catch (e: CristoException) {
                _state.update { it.copy(plans = emptyList(), searching = false, error = e.message) }
            }
        }
    }
}
