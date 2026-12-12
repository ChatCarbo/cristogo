package io.github.chatcarbo.cristogo

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/** Lieu favori : une gare avec un nom choisi (« Maison », « Travail »…). */
data class FavPlace(val label: String, val station: UInt)

/** Trajet favori ; `from == null` signifie « Ma position ». */
data class FavTrip(val from: UInt?, val to: UInt)

/**
 * Préférences locales : favoris et éléments à éviter. Rien d'autre n'est
 * enregistré, et rien ne quitte le téléphone.
 */
class Prefs(context: Context) {
    private val sp = context.getSharedPreferences("cristogo", Context.MODE_PRIVATE)

    var avoidModes: Set<UInt>
        get() = uints("avoid_modes")
        set(v) = putUints("avoid_modes", v)

    var avoidLines: Set<UInt>
        get() = uints("avoid_lines")
        set(v) = putUints("avoid_lines", v)

    var avoidStations: Set<UInt>
        get() = uints("avoid_stations")
        set(v) = putUints("avoid_stations", v)

    var places: List<FavPlace>
        get() = array("places").map { o -> FavPlace(o.getString("label"), o.getLong("station").toUInt()) }
        set(v) = putArray("places", v.map { JSONObject().put("label", it.label).put("station", it.station.toLong()) })

    var trips: List<FavTrip>
        get() = array("trips").map { o ->
            FavTrip(if (o.has("from")) o.getLong("from").toUInt() else null, o.getLong("to").toUInt())
        }
        set(v) = putArray(
            "trips",
            v.map { t -> JSONObject().put("to", t.to.toLong()).apply { t.from?.let { put("from", it.toLong()) } } },
        )

    private fun uints(key: String): Set<UInt> =
        sp.getString(key, "").orEmpty().split(',').mapNotNull { it.toUIntOrNull() }.toSet()

    private fun putUints(key: String, v: Set<UInt>) = sp.edit().putString(key, v.joinToString(",")).apply()

    private fun array(key: String): List<JSONObject> = try {
        val a = JSONArray(sp.getString(key, "[]"))
        (0 until a.length()).map { a.getJSONObject(it) }
    } catch (e: Exception) {
        emptyList()
    }

    private fun putArray(key: String, v: List<JSONObject>) =
        sp.edit().putString(key, JSONArray(v).toString()).apply()
}
