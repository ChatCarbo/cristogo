//! Calcul d'itinéraire : relie le réseau (`network.sqlite`) et le paquet
//! horaires (`timetable.bin`, mappé en mémoire) à l'algorithme RAPTOR.

use crate::network::Network;
use crate::{Error, Result, walk_minutes};
use cristogo_raptor::{Avoid, Leg, Mode, Query, Raptor, Timetable};
use memmap2::Mmap;
use std::fs::File;
use std::path::Path;

/// Point de départ ou d'arrivée.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Station(u32),
    Point { lat: f64, lon: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlanOptions {
    /// Jour du départ, en jours depuis le 1er janvier 1970 (heure de Paris).
    pub epoch_day: u32,
    /// Heure de départ, en minutes depuis minuit.
    pub minutes: u32,
    pub max_transfers: u8,
    pub avoid_lines: Vec<u32>,
    /// Modes à éviter (0 métro, 1 RER, 2 Transilien, 3 tram, 4 bus, 5 câble, 6 TER).
    pub avoid_modes: Vec<u32>,
    pub avoid_stations: Vec<u32>,
    /// Vitesse de marche en mètres par minute (75 = 4,5 km/h).
    pub walk_speed: f64,
    /// Distance de marche maximale au départ et à l'arrivée.
    pub max_walk_m: f64,
    /// Nombre de départs successifs à proposer en plus du front de Pareto.
    pub departures: u32,
}

impl Default for PlanOptions {
    fn default() -> Self {
        PlanOptions {
            epoch_day: 0,
            minutes: 0,
            max_transfers: 4,
            avoid_lines: Vec::new(),
            avoid_modes: Vec::new(),
            avoid_stations: Vec::new(),
            walk_speed: 75.0,
            max_walk_m: 1000.0,
            departures: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegKind {
    /// Trajet en véhicule.
    Ride,
    /// Marche (départ, arrivée ou correspondance entre deux gares).
    Walk,
    /// Changement de quai dans une même gare.
    Transfer,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JourneyLeg {
    pub kind: LegKind,
    pub line: Option<u32>,
    /// Gare de départ de l'étape (`None` pour la marche depuis un point GPS).
    pub from_station: Option<u32>,
    pub to_station: Option<u32>,
    /// Terminus de la course, pour afficher la direction.
    pub direction: Option<u32>,
    /// Minutes depuis minuit du jour de la requête (peut dépasser 1440).
    pub depart: u32,
    pub arrive: u32,
    /// Nombre d'arrêts parcourus.
    pub stops: u32,
    /// Coordonnées (lat, lon) des gares traversées, pour la carte.
    pub path: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JourneyPlan {
    pub depart: u32,
    pub arrive: u32,
    pub transfers: u32,
    pub legs: Vec<JourneyLeg>,
}

/// Un départ d'une course depuis une gare (prochains départs, composition manuelle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Departure {
    pub line: u32,
    /// Motif d'arrêts et rang de la course dans le paquet horaires.
    pub route: u32,
    pub trip: u32,
    /// -1 : course de la veille qui circule après minuit.
    pub day_offset: i8,
    /// Position de la gare de montée dans le motif.
    pub pos: u32,
    pub from_station: u32,
    /// Terminus.
    pub direction: u32,
    /// Minutes depuis minuit du jour de la requête.
    pub depart: u32,
}

/// Arrêt desservi par une course après la montée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TripStop {
    pub station: u32,
    pub pos: u32,
    pub arrive: u32,
}

pub struct Engine {
    pub network: Network,
    mmap: Mmap,
    /// Arrêts du paquet horaires de chaque gare.
    station_stops: Vec<Vec<u32>>,
}

impl Engine {
    pub fn open(network_path: &Path, timetable_path: &Path) -> Result<Engine> {
        let network = Network::open(network_path)?;
        let file = File::open(timetable_path)?;
        // SAFETY : le fichier est remplacé de façon atomique (renommage) lors des
        // mises à jour et jamais modifié en place, donc la projection reste valide.
        let mmap = unsafe { Mmap::map(&file)? };
        let tt = Timetable::from_bytes(&mmap)?;
        let mut station_stops = vec![Vec::new(); network.stations().len()];
        for (stop, &st) in tt.stop_station.iter().enumerate() {
            match station_stops.get_mut(st as usize) {
                Some(v) => v.push(stop as u32),
                None => {
                    return Err(Error::Invalid(
                        "paquet horaires et base réseau incompatibles".into(),
                    ));
                }
            }
        }
        Ok(Engine {
            network,
            mmap,
            station_stops,
        })
    }

    fn timetable(&self) -> Timetable<'_> {
        // Déjà vérifié à l'ouverture.
        Timetable::from_bytes(&self.mmap).expect("paquet horaires vérifié à l'ouverture")
    }

    /// Premier et dernier jour couverts par les horaires (jours depuis 1970).
    pub fn service_days(&self) -> (u32, u32) {
        let h = self.timetable().header;
        (h.start_day, h.start_day + h.num_days - 1)
    }

    fn endpoints(&self, place: Place, opts: &PlanOptions) -> Vec<(u32, u32)> {
        match place {
            Place::Station(s) => self
                .station_stops
                .get(s as usize)
                .map_or(Vec::new(), |v| v.iter().map(|&x| (x, 0)).collect()),
            Place::Point { lat, lon } => self
                .network
                .nearby(lat, lon, opts.max_walk_m, 40)
                .into_iter()
                .flat_map(|(s, d)| {
                    let w = walk_minutes(d, opts.walk_speed);
                    self.station_stops[s as usize].iter().map(move |&x| (x, w))
                })
                .collect(),
        }
    }

    /// Calcule les trajets : le plus rapide, ceux avec moins de correspondances,
    /// puis quelques départs suivants. Triés par heure d'arrivée.
    pub fn plan(&self, from: Place, to: Place, opts: &PlanOptions) -> Result<Vec<JourneyPlan>> {
        let tt = self.timetable();
        let day = self.check_day(opts.epoch_day)?;
        let modes: Vec<Mode> = opts
            .avoid_modes
            .iter()
            .filter_map(|&m| Mode::from_u32(m))
            .collect();
        let avoid = Avoid::new(&tt, &opts.avoid_lines, &modes, &opts.avoid_stations);
        let query = Query {
            origins: self.endpoints(from, opts),
            targets: self.endpoints(to, opts),
            day,
            depart: opts.minutes,
            max_transfers: opts.max_transfers,
        };
        if query.origins.is_empty() || query.targets.is_empty() {
            return Ok(Vec::new());
        }
        let mut raptor = Raptor::new(&tt);
        let mut journeys = raptor.route(&query, &avoid);
        if opts.departures > 0 {
            journeys.extend(raptor.successive(&query, &avoid, opts.departures as usize + 1));
        }
        journeys.sort_by_key(|j| (j.arrive, j.transfers, std::cmp::Reverse(j.depart)));
        journeys.dedup_by_key(|j| (j.depart, j.arrive, j.transfers));
        // Retire les trajets dominés (partir plus tôt pour arriver plus tard avec autant de changements).
        let mut kept: Vec<cristogo_raptor::Journey> = Vec::new();
        for j in journeys {
            if !kept
                .iter()
                .any(|k| k.depart >= j.depart && k.arrive <= j.arrive && k.transfers <= j.transfers)
            {
                kept.push(j);
            }
        }
        Ok(kept
            .iter()
            .map(|j| self.describe(&tt, j, from, to))
            .collect())
    }

    fn check_day(&self, epoch_day: u32) -> Result<u32> {
        let (first, last) = self.service_days();
        if epoch_day < first || epoch_day > last {
            return Err(Error::Invalid(format!(
                "les horaires couvrent les jours {first} à {last} (jours depuis 1970), pas le jour {epoch_day} : mettez à jour les données"
            )));
        }
        Ok(epoch_day - first)
    }

    /// Prochains départs d'une gare entre `minutes` et `minutes + horizon`,
    /// au plus `per_direction` par couple (ligne, terminus), triés par heure.
    /// Sert à « Autour de moi » et à la composition manuelle d'un trajet.
    pub fn departures(
        &self,
        station: u32,
        epoch_day: u32,
        minutes: u32,
        horizon: u32,
        per_direction: usize,
    ) -> Result<Vec<Departure>> {
        let tt = self.timetable();
        let day = self.check_day(epoch_day)?;
        let station_of = |stop: u32| tt.stop_station[stop as usize];
        let mut found: Vec<Departure> = Vec::new();
        let Some(stops) = self.station_stops.get(station as usize) else {
            return Ok(found);
        };
        for &stop in stops {
            for sr in tt.routes_at(stop as usize) {
                let (r, p) = (sr.route as usize, sr.pos as usize);
                let route_stops = tt.route_stops(r);
                if p + 1 >= route_stops.len() {
                    continue; // terminus : on ne monte pas
                }
                let direction = station_of(route_stops[route_stops.len() - 1]);
                for (offset, d) in [(-1i8, day.checked_sub(1)), (0, Some(day))] {
                    let Some(d) = d else { continue };
                    if d >= tt.header.num_days.min(cristogo_raptor::format::MAX_DAYS) {
                        continue;
                    }
                    let shift = if offset < 0 { 1440 } else { 0 };
                    let (from, to) = (minutes + shift, minutes + horizon + shift);
                    let mut taken = 0;
                    for k in 0..tt.route_n_trips(r) {
                        let dep = tt.departures[tt.time_index(r, k, p)] as u32;
                        if dep < from || dep > to || !tt.trip_runs(r, k, d) {
                            continue;
                        }
                        found.push(Departure {
                            line: tt.route_line[r],
                            route: r as u32,
                            trip: k as u32,
                            day_offset: offset,
                            pos: p as u32,
                            from_station: station,
                            direction,
                            depart: dep - shift,
                        });
                        taken += 1;
                        if taken >= per_direction {
                            break;
                        }
                    }
                }
            }
        }
        found.sort_by_key(|d| (d.depart, d.line, d.direction));
        let mut per: std::collections::HashMap<(u32, u32), usize> = Default::default();
        found.retain(|d| {
            let n = per.entry((d.line, d.direction)).or_default();
            *n += 1;
            *n <= per_direction
        });
        Ok(found)
    }

    fn check_trip(&self, tt: &Timetable, route: u32, trip: u32, pos: u32) -> Result<usize> {
        let r = route as usize;
        if r >= tt.n_routes()
            || trip as usize >= tt.route_n_trips(r)
            || pos as usize >= tt.route_stops(r).len()
        {
            return Err(Error::Invalid("course inconnue".into()));
        }
        Ok(r)
    }

    /// Arrêts suivants d'une course après la position `pos`, avec l'heure
    /// d'arrivée dans le repère du jour de la requête.
    pub fn trip_stops(&self, dep: &Departure) -> Result<Vec<TripStop>> {
        let tt = self.timetable();
        let r = self.check_trip(&tt, dep.route, dep.trip, dep.pos)?;
        let shift = if dep.day_offset < 0 { 1440 } else { 0 };
        let stops = tt.route_stops(r);
        Ok(((dep.pos as usize + 1)..stops.len())
            .map(|p| TripStop {
                station: tt.stop_station[stops[p] as usize],
                pos: p as u32,
                arrive: (tt.arrivals[tt.time_index(r, dep.trip as usize, p)] as u32)
                    .saturating_sub(shift),
            })
            .collect())
    }

    /// Étape « en véhicule » d'une course, de `dep.pos` jusqu'à `to_pos`.
    pub fn ride_leg(&self, dep: &Departure, to_pos: u32) -> Result<JourneyLeg> {
        let tt = self.timetable();
        let r = self.check_trip(&tt, dep.route, dep.trip, to_pos)?;
        if to_pos <= dep.pos {
            return Err(Error::Invalid("arrêt de descente avant la montée".into()));
        }
        let shift = if dep.day_offset < 0 { 1440 } else { 0 };
        let stops = tt.route_stops(r);
        let station = |p: usize| tt.stop_station[stops[p] as usize];
        let k = dep.trip as usize;
        Ok(JourneyLeg {
            kind: LegKind::Ride,
            line: Some(tt.route_line[r]),
            from_station: Some(station(dep.pos as usize)),
            to_station: Some(station(to_pos as usize)),
            direction: Some(station(stops.len() - 1)),
            depart: (tt.departures[tt.time_index(r, k, dep.pos as usize)] as u32)
                .saturating_sub(shift),
            arrive: (tt.arrivals[tt.time_index(r, k, to_pos as usize)] as u32)
                .saturating_sub(shift),
            stops: to_pos - dep.pos,
            path: (dep.pos as usize..=to_pos as usize)
                .map(|p| self.station_pos(station(p)))
                .collect(),
        })
    }

    /// Gares voisines joignables à pied depuis une gare, avec la durée de marche.
    pub fn walks_from(&self, station: u32) -> Vec<(u32, u32)> {
        let tt = self.timetable();
        let mut best: std::collections::BTreeMap<u32, u32> = Default::default();
        for &stop in self
            .station_stops
            .get(station as usize)
            .into_iter()
            .flatten()
        {
            for t in tt.transfers_from(stop as usize) {
                let s = tt.stop_station[t.to as usize];
                if s != station {
                    let e = best.entry(s).or_insert(t.minutes);
                    *e = (*e).min(t.minutes);
                }
            }
        }
        let mut v: Vec<(u32, u32)> = best.into_iter().collect();
        v.sort_by_key(|&(s, m)| (m, s));
        v
    }

    fn station_pos(&self, s: u32) -> (f64, f64) {
        let st = &self.network.stations()[s as usize];
        (st.lat, st.lon)
    }

    fn describe(
        &self,
        tt: &Timetable,
        j: &cristogo_raptor::Journey,
        from: Place,
        to: Place,
    ) -> JourneyPlan {
        let station = |stop: u32| tt.stop_station[stop as usize];
        let mut legs = Vec::new();
        let mut t = j.depart;
        for leg in &j.legs {
            match *leg {
                Leg::Access { to: stop, minutes } => {
                    if minutes > 0
                        && let Place::Point { lat, lon } = from
                    {
                        let s = station(stop);
                        legs.push(JourneyLeg {
                            kind: LegKind::Walk,
                            line: None,
                            from_station: None,
                            to_station: Some(s),
                            direction: None,
                            depart: t,
                            arrive: t + minutes,
                            stops: 0,
                            path: vec![(lat, lon), self.station_pos(s)],
                        });
                    }
                    t += minutes;
                }
                Leg::Ride {
                    route,
                    from: a,
                    to: b,
                    board_pos,
                    alight_pos,
                    depart,
                    arrive,
                    ..
                } => {
                    let stops = tt.route_stops(route as usize);
                    let path = stops[board_pos as usize..=alight_pos as usize]
                        .iter()
                        .map(|&s| self.station_pos(station(s)))
                        .collect();
                    legs.push(JourneyLeg {
                        kind: LegKind::Ride,
                        line: Some(tt.route_line[route as usize]),
                        from_station: Some(station(a)),
                        to_station: Some(station(b)),
                        direction: stops.last().map(|&s| station(s)),
                        depart,
                        arrive,
                        stops: alight_pos - board_pos,
                        path,
                    });
                    t = arrive;
                }
                Leg::Walk {
                    from: a,
                    to: b,
                    minutes,
                } => {
                    let (sa, sb) = (station(a), station(b));
                    legs.push(JourneyLeg {
                        kind: if sa == sb {
                            LegKind::Transfer
                        } else {
                            LegKind::Walk
                        },
                        line: None,
                        from_station: Some(sa),
                        to_station: Some(sb),
                        direction: None,
                        depart: t,
                        arrive: t + minutes,
                        stops: 0,
                        path: vec![self.station_pos(sa), self.station_pos(sb)],
                    });
                    t += minutes;
                }
                Leg::Egress {
                    from: stop,
                    minutes,
                } => {
                    if minutes > 0
                        && let Place::Point { lat, lon } = to
                    {
                        let s = station(stop);
                        legs.push(JourneyLeg {
                            kind: LegKind::Walk,
                            line: None,
                            from_station: Some(s),
                            to_station: None,
                            direction: None,
                            depart: t,
                            arrive: t + minutes,
                            stops: 0,
                            path: vec![self.station_pos(s), (lat, lon)],
                        });
                    }
                    t += minutes;
                }
            }
        }
        JourneyPlan {
            depart: j.depart,
            arrive: j.arrive,
            transfers: j.transfers,
            legs,
        }
    }
}
