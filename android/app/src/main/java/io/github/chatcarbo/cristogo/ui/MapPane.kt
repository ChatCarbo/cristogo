package io.github.chatcarbo.cristogo.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import io.github.chatcarbo.cristogo.GeoPoint
import io.github.chatcarbo.cristogo.core.LegType
import io.github.chatcarbo.cristogo.core.LineInfo
import io.github.chatcarbo.cristogo.core.PlanInfo
import org.maplibre.android.MapLibre
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.geometry.LatLngBounds
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.expressions.Expression
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.LineLayer
import org.maplibre.android.style.layers.PropertyFactory
import org.maplibre.android.style.sources.GeoJsonSource
import org.maplibre.geojson.Feature
import org.maplibre.geojson.FeatureCollection
import org.maplibre.geojson.LineString
import org.maplibre.geojson.Point

/** Fond de carte gratuit et sans clé. */
private const val STYLE_URL = "https://tiles.openfreemap.org/styles/liberty"
private const val SOURCE = "trajet"
private const val ME = "moi"

@Composable
fun MapPane(
    plan: PlanInfo?,
    lines: Map<UInt, LineInfo>,
    location: GeoPoint?,
    /** Hauteur (px) cachée par le panneau du bas, pour centrer le trajet au-dessus. */
    bottomPaddingPx: Int,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val mapView = remember {
        MapLibre.getInstance(context)
        MapView(context).apply { onCreate(null) }
    }
    var map by remember { mutableStateOf<MapLibreMap?>(null) }

    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_START -> mapView.onStart()
                Lifecycle.Event.ON_RESUME -> mapView.onResume()
                Lifecycle.Event.ON_PAUSE -> mapView.onPause()
                Lifecycle.Event.ON_STOP -> mapView.onStop()
                else -> {}
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            mapView.onDestroy()
        }
    }

    LaunchedEffect(mapView) {
        mapView.getMapAsync { m ->
            m.cameraPosition = CameraPosition.Builder().target(LatLng(48.8566, 2.3522)).zoom(10.5).build()
            m.setStyle(Style.Builder().fromUri(STYLE_URL)) { style ->
                style.addSource(GeoJsonSource(SOURCE))
                style.addSource(GeoJsonSource(ME))
                style.addLayer(
                    LineLayer("trajet-ligne", SOURCE).withProperties(
                        PropertyFactory.lineColor(Expression.get("couleur")),
                        PropertyFactory.lineWidth(Expression.get("largeur")),
                        PropertyFactory.lineCap("round"),
                        PropertyFactory.lineJoin("round"),
                    ),
                )
                style.addLayer(
                    CircleLayer("moi-halo", ME).withProperties(
                        PropertyFactory.circleRadius(16f),
                        PropertyFactory.circleColor("#13897E"),
                        PropertyFactory.circleOpacity(0.18f),
                    ),
                )
                style.addLayer(
                    CircleLayer("moi-point", ME).withProperties(
                        PropertyFactory.circleRadius(6f),
                        PropertyFactory.circleColor("#13897E"),
                        PropertyFactory.circleStrokeColor("#FFFFFF"),
                        PropertyFactory.circleStrokeWidth(3f),
                    ),
                )
                map = m
            }
        }
    }

    LaunchedEffect(map, location) {
        val m = map ?: return@LaunchedEffect
        val style = m.style ?: return@LaunchedEffect
        val features = listOfNotNull(location?.let { Feature.fromGeometry(Point.fromLngLat(it.lon, it.lat)) })
        style.getSourceAs<GeoJsonSource>(ME)?.setGeoJson(FeatureCollection.fromFeatures(features))
        if (location != null && plan == null) {
            m.easeCamera(CameraUpdateFactory.newLatLngZoom(LatLng(location.lat, location.lon), 15.0))
        }
    }

    LaunchedEffect(map, plan, bottomPaddingPx) {
        val m = map ?: return@LaunchedEffect
        val style = m.style ?: return@LaunchedEffect
        val features = plan?.legs.orEmpty().filter { it.path.size >= 2 }.map { leg ->
            val line = leg.line?.let { lines[it] }
            Feature.fromGeometry(LineString.fromLngLats(leg.path.map { Point.fromLngLat(it.lon, it.lat) })).apply {
                addStringProperty("couleur", if (leg.kind == LegType.RIDE && line != null) hexColor(line.color) else "#777777")
                addNumberProperty("largeur", if (leg.kind == LegType.RIDE) 5.0 else 3.0)
            }
        }
        style.getSourceAs<GeoJsonSource>(SOURCE)?.setGeoJson(FeatureCollection.fromFeatures(features))
        val points = plan?.legs.orEmpty().flatMap { it.path }
        if (points.size >= 2) {
            val bounds = LatLngBounds.Builder().apply { points.forEach { include(LatLng(it.lat, it.lon)) } }.build()
            m.easeCamera(CameraUpdateFactory.newLatLngBounds(bounds, 80, 160, 80, bottomPaddingPx + 40))
        }
    }

    AndroidView(factory = { mapView }, modifier = modifier)
}
