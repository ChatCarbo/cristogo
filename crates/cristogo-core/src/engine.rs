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
        let (first, last) = self.service_days();
        if opts.epoch_day < first || opts.epoch_day > last {
            return Err(Error::Invalid(format!(
                "les horaires couvrent les jours {first} à {last} (jours depuis 1970), pas le jour {} : mettez à jour les données",
                opts.epoch_day
            )));
        }
        let modes: Vec<Mode> = opts
            .avoid_modes
            .iter()
            .filter_map(|&m| Mode::from_u32(m))
            .collect();
        let avoid = Avoid::new(&tt, &opts.avoid_lines, &modes, &opts.avoid_stations);
        let query = Query {
            origins: self.endpoints(from, opts),
            targets: self.endpoints(to, opts),
            day: opts.epoch_day - first,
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
