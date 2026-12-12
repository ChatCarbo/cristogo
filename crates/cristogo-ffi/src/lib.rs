//! Façade UniFFI du cœur CristoGo, appelée depuis Kotlin.
//!
//! Les liaisons Kotlin sont générées par `uniffi-bindgen` à partir de la
//! bibliothèque compilée (voir README, section Android).

use cristogo_core::{Departure, Engine, JourneyLeg, LegKind, Place, PlanOptions};
use std::path::Path;
use std::sync::Arc;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum CristoError {
    #[error("{message}")]
    Failure { message: String },
}

impl From<cristogo_core::Error> for CristoError {
    fn from(e: cristogo_core::Error) -> Self {
        CristoError::Failure {
            message: e.to_string(),
        }
    }
}

#[derive(uniffi::Record)]
pub struct LineInfo {
    pub idx: u32,
    pub id: String,
    pub short_name: String,
    pub long_name: String,
    /// 0 métro, 1 RER, 2 Transilien, 3 tram, 4 bus, 5 câble, 6 TER
    pub mode: u32,
    /// 0xRRGGBB
    pub color: u32,
    pub text_color: u32,
    pub replacement: bool,
}

#[derive(uniffi::Record)]
pub struct StationInfo {
    pub idx: u32,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// false = hors forfait Navigo
    pub navigo: bool,
    pub lines: Vec<u32>,
}

#[derive(uniffi::Record)]
pub struct NearbyStation {
    pub station: StationInfo,
    pub distance_m: f64,
}

#[derive(uniffi::Record)]
pub struct ServiceDays {
    /// Jours depuis le 1er janvier 1970.
    pub first: u32,
    pub last: u32,
}

#[derive(uniffi::Enum)]
pub enum PlaceArg {
    Station { idx: u32 },
    Point { lat: f64, lon: f64 },
}

#[derive(uniffi::Record)]
pub struct PlanRequest {
    pub from: PlaceArg,
    pub to: PlaceArg,
    /// Jour du départ, en jours depuis le 1er janvier 1970 (heure de Paris).
    pub epoch_day: u32,
    /// Heure de départ, en minutes depuis minuit.
    pub minutes: u32,
    #[uniffi(default = 4)]
    pub max_transfers: u8,
    #[uniffi(default = [])]
    pub avoid_lines: Vec<u32>,
    #[uniffi(default = [])]
    pub avoid_modes: Vec<u32>,
    #[uniffi(default = [])]
    pub avoid_stations: Vec<u32>,
    #[uniffi(default = 75.0)]
    pub walk_speed: f64,
    #[uniffi(default = 1000.0)]
    pub max_walk_m: f64,
    #[uniffi(default = 3)]
    pub departures: u32,
}

#[derive(uniffi::Enum)]
pub enum LegType {
    Ride,
    Walk,
    Transfer,
}

#[derive(uniffi::Record)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

#[derive(uniffi::Record)]
pub struct LegInfo {
    pub kind: LegType,
    pub line: Option<u32>,
    pub from_station: Option<u32>,
    pub to_station: Option<u32>,
    pub direction: Option<u32>,
    /// Minutes depuis minuit du jour de la requête (peut dépasser 1440).
    pub depart: u32,
    pub arrive: u32,
    pub stops: u32,
    pub path: Vec<LatLon>,
}

#[derive(uniffi::Record)]
pub struct PlanInfo {
    pub depart: u32,
    pub arrive: u32,
    pub transfers: u32,
    pub legs: Vec<LegInfo>,
}

/// Départ d'une course depuis une gare. Les champs `route`, `trip`,
/// `day_offset` et `pos` identifient la course : on les renvoie tels quels à
/// `trip_stops` et `ride_leg`.
#[derive(uniffi::Record)]
pub struct DepartureInfo {
    pub line: u32,
    pub route: u32,
    pub trip: u32,
    pub day_offset: i8,
    pub pos: u32,
    pub from_station: u32,
    pub direction: u32,
    pub depart: u32,
}

#[derive(uniffi::Record)]
pub struct TripStopInfo {
    pub station: u32,
    pub pos: u32,
    pub arrive: u32,
}

#[derive(uniffi::Record)]
pub struct WalkOption {
    pub station: u32,
    pub minutes: u32,
}

/// Décompresse un paquet `.zst` vers `dst`, de façon atomique : écriture dans
/// `dst.tmp` puis renommage, pour ne jamais laisser un fichier à moitié écrit.
#[uniffi::export]
pub fn decompress_zstd(src: String, dst: String) -> Result<(), CristoError> {
    let fail = |e: std::io::Error| CristoError::Failure {
        message: format!("décompression de {src} : {e}"),
    };
    let tmp = format!("{dst}.tmp");
    {
        let input = std::io::BufReader::new(std::fs::File::open(&src).map_err(fail)?);
        let mut out = std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(fail)?);
        zstd::stream::copy_decode(input, &mut out).map_err(fail)?;
        use std::io::Write;
        out.flush().map_err(fail)?;
        out.get_ref().sync_all().map_err(fail)?;
    }
    std::fs::rename(&tmp, &dst).map_err(fail)?;
    Ok(())
}

#[derive(uniffi::Object)]
pub struct CristoGo {
    engine: Engine,
}

fn station_info(s: &cristogo_core::Station) -> StationInfo {
    StationInfo {
        idx: s.idx,
        name: s.name.clone(),
        lat: s.lat,
        lon: s.lon,
        navigo: s.navigo,
        lines: s.lines.clone(),
    }
}

fn departure(d: &DepartureInfo) -> Departure {
    Departure {
        line: d.line,
        route: d.route,
        trip: d.trip,
        day_offset: d.day_offset,
        pos: d.pos,
        from_station: d.from_station,
        direction: d.direction,
        depart: d.depart,
    }
}

fn leg_info(l: JourneyLeg) -> LegInfo {
    LegInfo {
        kind: match l.kind {
            LegKind::Ride => LegType::Ride,
            LegKind::Walk => LegType::Walk,
            LegKind::Transfer => LegType::Transfer,
        },
        line: l.line,
        from_station: l.from_station,
        to_station: l.to_station,
        direction: l.direction,
        depart: l.depart,
        arrive: l.arrive,
        stops: l.stops,
        path: l
            .path
            .into_iter()
            .map(|(lat, lon)| LatLon { lat, lon })
            .collect(),
    }
}

fn place(p: PlaceArg) -> Place {
    match p {
        PlaceArg::Station { idx } => Place::Station(idx),
        PlaceArg::Point { lat, lon } => Place::Point { lat, lon },
    }
}

#[uniffi::export]
impl CristoGo {
    /// Ouvre `network.sqlite` et `timetable.bin` (déjà décompressés).
    #[uniffi::constructor]
    pub fn open(network_path: String, timetable_path: String) -> Result<Arc<Self>, CristoError> {
        let engine = Engine::open(Path::new(&network_path), Path::new(&timetable_path))?;
        Ok(Arc::new(CristoGo { engine }))
    }

    pub fn data_version(&self) -> Option<String> {
        self.engine.network.meta("version")
    }

    pub fn service_days(&self) -> ServiceDays {
        let (first, last) = self.engine.service_days();
        ServiceDays { first, last }
    }

    pub fn lines(&self) -> Vec<LineInfo> {
        self.engine
            .network
            .lines()
            .iter()
            .map(|l| LineInfo {
                idx: l.idx,
                id: l.id.clone(),
                short_name: l.short_name.clone(),
                long_name: l.long_name.clone(),
                mode: l.mode,
                color: l.color,
                text_color: l.text_color,
                replacement: l.replacement,
            })
            .collect()
    }

    pub fn station(&self, idx: u32) -> Option<StationInfo> {
        self.engine.network.station(idx).map(station_info)
    }

    /// Gares desservies par au moins une ligne d'un des modes donnés (carte).
    pub fn stations_with_modes(&self, modes: Vec<u32>) -> Vec<StationInfo> {
        let net = &self.engine.network;
        net.stations()
            .iter()
            .filter(|s| {
                s.lines
                    .iter()
                    .any(|&l| net.line(l).is_some_and(|l| modes.contains(&l.mode)))
            })
            .map(station_info)
            .collect()
    }

    pub fn search(&self, query: String, limit: u32) -> Result<Vec<StationInfo>, CristoError> {
        Ok(self
            .engine
            .network
            .search(&query, limit)?
            .iter()
            .map(station_info)
            .collect())
    }

    pub fn nearby(&self, lat: f64, lon: f64, radius_m: f64, limit: u32) -> Vec<NearbyStation> {
        let net = &self.engine.network;
        net.nearby(lat, lon, radius_m, limit as usize)
            .into_iter()
            .filter_map(|(i, d)| {
                net.station(i).map(|s| NearbyStation {
                    station: station_info(s),
                    distance_m: d,
                })
            })
            .collect()
    }

    /// Tracés encodés (polyline Google, précision 1e-5) d'une ligne.
    pub fn line_shapes(&self, line: u32) -> Result<Vec<String>, CristoError> {
        Ok(self.engine.network.line_shapes(line)?)
    }

    pub fn plan(&self, request: PlanRequest) -> Result<Vec<PlanInfo>, CristoError> {
        let opts = PlanOptions {
            epoch_day: request.epoch_day,
            minutes: request.minutes,
            max_transfers: request.max_transfers,
            avoid_lines: request.avoid_lines,
            avoid_modes: request.avoid_modes,
            avoid_stations: request.avoid_stations,
            walk_speed: request.walk_speed,
            max_walk_m: request.max_walk_m,
            departures: request.departures,
        };
        let plans = self
            .engine
            .plan(place(request.from), place(request.to), &opts)?;
        Ok(plans
            .into_iter()
            .map(|p| PlanInfo {
                depart: p.depart,
                arrive: p.arrive,
                transfers: p.transfers,
                legs: p.legs.into_iter().map(leg_info).collect(),
            })
            .collect())
    }

    /// Prochains départs d'une gare dans les `horizon` minutes suivantes.
    pub fn departures(
        &self,
        station: u32,
        epoch_day: u32,
        minutes: u32,
        horizon: u32,
        per_direction: u32,
    ) -> Result<Vec<DepartureInfo>, CristoError> {
        Ok(self
            .engine
            .departures(station, epoch_day, minutes, horizon, per_direction as usize)?
            .into_iter()
            .map(|d| DepartureInfo {
                line: d.line,
                route: d.route,
                trip: d.trip,
                day_offset: d.day_offset,
                pos: d.pos,
                from_station: d.from_station,
                direction: d.direction,
                depart: d.depart,
            })
            .collect())
    }

    /// Arrêts suivants de la course d'un départ.
    pub fn trip_stops(&self, dep: DepartureInfo) -> Result<Vec<TripStopInfo>, CristoError> {
        Ok(self
            .engine
            .trip_stops(&departure(&dep))?
            .into_iter()
            .map(|s| TripStopInfo {
                station: s.station,
                pos: s.pos,
                arrive: s.arrive,
            })
            .collect())
    }

    /// Étape en véhicule, de la gare du départ jusqu'à la position `to_pos`.
    pub fn ride_leg(&self, dep: DepartureInfo, to_pos: u32) -> Result<LegInfo, CristoError> {
        Ok(leg_info(self.engine.ride_leg(&departure(&dep), to_pos)?))
    }

    /// Étape à pied entre deux gares (durée de la correspondance du paquet horaires).
    pub fn walks_from(&self, station: u32) -> Vec<WalkOption> {
        self.engine
            .walks_from(station)
            .into_iter()
            .map(|(station, minutes)| WalkOption { station, minutes })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decompression() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.zst");
        let dst = dir.path().join("a");
        std::fs::write(&src, zstd::encode_all(&b"bonjour CristoGo"[..], 3).unwrap()).unwrap();
        decompress_zstd(src.display().to_string(), dst.display().to_string()).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"bonjour CristoGo");
        assert!(
            decompress_zstd(
                dst.display().to_string(),
                dir.path().join("b").display().to_string()
            )
            .is_err()
        );
    }
}
