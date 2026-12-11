//! Algorithme RAPTOR (Delling, Pajor, Werneck, Microsoft Research, 2012).
//!
//! Le calcul se fait par tours : le tour `k` donne la meilleure heure
//! d'arrivée à chaque arrêt avec au plus `k` véhicules. On obtient ainsi
//! directement le front de Pareto « heure d'arrivée × correspondances ».
//!
//! Les évitements (lignes, modes, gares) sont des masques de bits consultés
//! pendant le balayage : une route masquée n'est jamais parcourue, et une gare
//! masquée ne permet ni de monter, ni de descendre, ni de marcher depuis ou vers
//! elle (les trains la traversent quand même).

use crate::format::{MAX_DAYS, Mode, Timetable};

pub const UNREACHED: u32 = u32::MAX;

/// Ensemble de bits de taille fixe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    pub fn new(n: usize) -> Self {
        BitSet {
            words: vec![0; n.div_ceil(64)],
        }
    }
    #[inline]
    pub fn get(&self, i: usize) -> bool {
        self.words[i / 64] >> (i % 64) & 1 != 0
    }
    #[inline]
    pub fn set(&mut self, i: usize) {
        self.words[i / 64] |= 1 << (i % 64);
    }
    pub fn clear_all(&mut self) {
        self.words.iter_mut().for_each(|w| *w = 0);
    }
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }
}

/// Ce qu'il faut éviter pendant une recherche.
#[derive(Debug, Clone)]
pub struct Avoid {
    routes: BitSet,
    stops: BitSet,
}

impl Avoid {
    /// Rien à éviter.
    pub fn none(tt: &Timetable) -> Self {
        Avoid {
            routes: BitSet::new(tt.n_routes()),
            stops: BitSet::new(tt.n_stops()),
        }
    }

    /// `lines` : indices `line_idx` ; `stations` : indices `station_idx` de `network.sqlite`.
    pub fn new(tt: &Timetable, lines: &[u32], modes: &[Mode], stations: &[u32]) -> Self {
        let mut a = Avoid::none(tt);
        for r in 0..tt.n_routes() {
            let line = tt.route_line[r];
            if lines.contains(&line) || tt.route_mode(r).is_some_and(|m| modes.contains(&m)) {
                a.routes.set(r);
            }
        }
        for (s, station) in tt.stop_station.iter().enumerate() {
            if stations.contains(station) {
                a.stops.set(s);
            }
        }
        a
    }

    pub fn avoid_route(&mut self, r: usize) {
        self.routes.set(r);
    }

    pub fn route_avoided(&self, r: usize) -> bool {
        self.routes.get(r)
    }

    pub fn stop_avoided(&self, s: usize) -> bool {
        self.stops.get(s)
    }
}

/// Requête d'itinéraire, au départ à une heure donnée.
#[derive(Debug, Clone)]
pub struct Query {
    /// Arrêts de départ possibles et minutes de marche pour les atteindre.
    pub origins: Vec<(u32, u32)>,
    /// Arrêts d'arrivée possibles et minutes de marche ensuite jusqu'à la destination.
    pub targets: Vec<(u32, u32)>,
    /// Jour de service (0 = premier jour du paquet).
    pub day: u32,
    /// Heure de départ, en minutes depuis minuit du jour `day`.
    pub depart: u32,
    /// Nombre maximal de correspondances (0 = trajet direct).
    pub max_transfers: u8,
}

/// Une étape d'un trajet. Les heures sont en minutes depuis minuit du jour de la requête.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leg {
    /// Marche depuis le point de départ jusqu'au premier arrêt.
    Access { to: u32, minutes: u32 },
    Ride {
        route: u32,
        /// Indice de la course dans la route.
        trip: u32,
        /// -1 si la course appartient au jour de service précédent (après minuit).
        day_offset: i8,
        from: u32,
        to: u32,
        board_pos: u32,
        alight_pos: u32,
        depart: u32,
        arrive: u32,
    },
    /// Correspondance à pied entre deux arrêts.
    Walk { from: u32, to: u32, minutes: u32 },
    /// Marche depuis le dernier arrêt jusqu'à la destination.
    Egress { from: u32, minutes: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Journey {
    pub legs: Vec<Leg>,
    /// Heure de départ du point d'origine (à pied compris).
    pub depart: u32,
    /// Heure d'arrivée à destination (à pied compris).
    pub arrive: u32,
    pub transfers: u32,
}

impl Journey {
    pub fn rides(&self) -> impl Iterator<Item = &Leg> {
        self.legs.iter().filter(|l| matches!(l, Leg::Ride { .. }))
    }
}

#[derive(Debug, Clone, Copy)]
enum RideLabel {
    None,
    Origin {
        walk: u32,
    },
    Ride {
        route: u32,
        trip: u32,
        day_offset: i8,
        board_pos: u32,
        alight_pos: u32,
    },
}

#[derive(Debug, Clone, Copy)]
struct WalkLabel {
    from: u32,
    minutes: u32,
}

/// État réutilisable entre recherches (évite de réallouer à chaque calcul).
pub struct Raptor<'a> {
    tt: &'a Timetable<'a>,
    /// Par tour : arrivée par un véhicule (ou origine) et arrivée à pied.
    ride: Vec<Vec<u32>>,
    walk: Vec<Vec<u32>>,
    ride_label: Vec<Vec<RideLabel>>,
    walk_label: Vec<Vec<WalkLabel>>,
    best: Vec<u32>,
    /// Meilleure arrivée par un véhicule (ou l'origine), tous tours confondus.
    /// Distincte de `best`, car une arrivée à pied plus tôt n'empêche pas
    /// une correspondance à pied depuis une arrivée en véhicule plus tardive.
    best_ride: Vec<u32>,
    /// Meilleure arrivée avec au plus `k - 1` véhicules, figée au début du tour `k`.
    prev_best: Vec<u32>,
    marked: BitSet,
    route_from: Vec<u32>,
    routes_touched: Vec<u32>,
}

impl<'a> Raptor<'a> {
    pub fn new(tt: &'a Timetable<'a>) -> Self {
        Raptor {
            tt,
            ride: Vec::new(),
            walk: Vec::new(),
            ride_label: Vec::new(),
            walk_label: Vec::new(),
            best: vec![UNREACHED; tt.n_stops()],
            prev_best: vec![UNREACHED; tt.n_stops()],
            best_ride: vec![UNREACHED; tt.n_stops()],
            marked: BitSet::new(tt.n_stops()),
            route_from: vec![u32::MAX; tt.n_routes()],
            routes_touched: Vec::new(),
        }
    }

    fn reset(&mut self, rounds: usize) {
        let n = self.tt.n_stops();
        while self.ride.len() < rounds {
            self.ride.push(vec![UNREACHED; n]);
            self.walk.push(vec![UNREACHED; n]);
            self.ride_label.push(vec![RideLabel::None; n]);
            self.walk_label.push(vec![
                WalkLabel {
                    from: 0,
                    minutes: 0
                };
                n
            ]);
        }
        for k in 0..rounds {
            self.ride[k].fill(UNREACHED);
            self.walk[k].fill(UNREACHED);
            self.ride_label[k].fill(RideLabel::None);
        }
        self.best.fill(UNREACHED);
        self.best_ride.fill(UNREACHED);
        self.marked.clear_all();
    }

    #[inline]
    fn tau(&self, k: usize, s: usize) -> u32 {
        self.ride[k][s].min(self.walk[k][s])
    }

    /// Première course de la route `r` qu'on peut prendre à la position `p`
    /// à partir de l'heure `t` (minutes, jour de la requête). Cherche aussi
    /// dans les courses de la veille qui circulent après minuit.
    fn earliest_trip(&self, r: usize, p: usize, t: u32, day: u32) -> Option<(u32, i8, u32)> {
        let tt = self.tt;
        let n_trips = tt.route_n_trips(r);
        let mut best: Option<(u32, i8, u32)> = None;
        for (offset, d) in [(-1i8, day.checked_sub(1)), (0, Some(day))] {
            let Some(d) = d else { continue };
            if d >= tt.header.num_days.min(MAX_DAYS) {
                continue;
            }
            let shift = if offset < 0 { 1440 } else { 0 };
            if t + shift > u16::MAX as u32 {
                continue;
            }
            let local = t + shift; // heure dans le repère du jour de service d
            // Les départs à la position p sont croissants avec k (pas de dépassement).
            let (mut lo, mut hi) = (0usize, n_trips);
            while lo < hi {
                let mid = (lo + hi) / 2;
                if (tt.departures[tt.time_index(r, mid, p)] as u32) < local {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            for k in lo..n_trips {
                let dep = tt.departures[tt.time_index(r, k, p)] as u32;
                if best.is_some_and(|b| dep - shift >= b.2) {
                    break;
                }
                if tt.trip_runs(r, k, d) {
                    best = Some((k as u32, offset, dep - shift));
                    break;
                }
            }
        }
        best
    }

    /// Calcule les trajets Pareto-optimaux (heure d'arrivée × correspondances).
    /// Le premier trajet est celui qui arrive le plus tôt avec le moins de véhicules.
    pub fn route(&mut self, q: &Query, avoid: &Avoid) -> Vec<Journey> {
        let tt = self.tt;
        let rounds = q.max_transfers as usize + 2; // tour 0 = origine, puis 1 tour par véhicule
        self.reset(rounds);

        let mut target_walk: Vec<Option<u32>> = vec![None; tt.n_stops()];
        for &(s, w) in &q.targets {
            if !avoid.stop_avoided(s as usize) {
                let e = &mut target_walk[s as usize];
                *e = Some(e.map_or(w, |x| x.min(w)));
            }
        }
        let mut best_target = UNREACHED;
        let target_arrival = |this: &Self, k: usize| -> u32 {
            q.targets
                .iter()
                .filter(|(s, _)| target_walk[*s as usize].is_some())
                .map(|&(s, w)| this.tau(k, s as usize).saturating_add(w))
                .min()
                .unwrap_or(UNREACHED)
        };

        // Tour 0 : marche jusqu'aux arrêts de départ.
        for &(s, w) in &q.origins {
            let s = s as usize;
            if avoid.stop_avoided(s) {
                continue;
            }
            let t = q.depart + w;
            if t < self.ride[0][s] {
                self.ride[0][s] = t;
                self.ride_label[0][s] = RideLabel::Origin { walk: w };
                self.best[s] = t;
                self.best_ride[s] = t;
                self.marked.set(s);
            }
        }
        self.relax_transfers(0, avoid);
        best_target = best_target.min(target_arrival(self, 0));

        let mut results: Vec<(usize, u32)> = Vec::new();
        if best_target != UNREACHED {
            results.push((0, best_target));
        }

        for k in 1..rounds {
            self.prev_best.copy_from_slice(&self.best);
            // Routes à parcourir, depuis la première position marquée.
            self.routes_touched.clear();
            for s in 0..tt.n_stops() {
                if !self.marked.get(s) {
                    continue;
                }
                for sr in tt.routes_at(s) {
                    let r = sr.route as usize;
                    if avoid.route_avoided(r) {
                        continue;
                    }
                    if self.route_from[r] == u32::MAX {
                        self.routes_touched.push(sr.route);
                        self.route_from[r] = sr.pos;
                    } else {
                        self.route_from[r] = self.route_from[r].min(sr.pos);
                    }
                }
            }
            self.marked.clear_all();
            if self.routes_touched.is_empty() {
                break;
            }

            let touched = std::mem::take(&mut self.routes_touched);
            for &r in &touched {
                let r = r as usize;
                let start = self.route_from[r] as usize;
                self.route_from[r] = u32::MAX;
                let stops = tt.route_stops(r);
                // (course, décalage de jour, position de montée)
                let mut current: Option<(u32, i8, u32)> = None;
                for (p, &s) in stops.iter().enumerate().skip(start) {
                    let s = s as usize;
                    let stop_ok = !avoid.stop_avoided(s);
                    if let Some((trip, off, board)) = current
                        && stop_ok
                    {
                        let arr = (tt.arrivals[tt.time_index(r, trip as usize, p)] as i64
                            + off as i64 * 1440)
                            .max(0) as u32;
                        if arr < self.best_ride[s].min(best_target) {
                            self.ride[k][s] = arr;
                            self.ride_label[k][s] = RideLabel::Ride {
                                route: r as u32,
                                trip,
                                day_offset: off,
                                board_pos: board,
                                alight_pos: p as u32,
                            };
                            self.best_ride[s] = arr;
                            self.best[s] = self.best[s].min(arr);
                            self.marked.set(s);
                        }
                    }
                    // Peut-on monter dans une course plus tôt ici ?
                    let prev = self.prev_best[s];
                    if stop_ok && prev != UNREACHED {
                        let cur_dep = current.map(|(trip, off, _)| {
                            tt.departures[tt.time_index(r, trip as usize, p)] as i64
                                + off as i64 * 1440
                        });
                        if cur_dep.is_none_or(|d| prev as i64 <= d)
                            && let Some((trip, off, dep)) = self.earliest_trip(r, p, prev, q.day)
                            && cur_dep.is_none_or(|d| (dep as i64) < d)
                        {
                            current = Some((trip, off, p as u32));
                        }
                    }
                }
            }
            self.routes_touched = touched;

            self.relax_transfers(k, avoid);
            let arr = target_arrival(self, k);
            if arr < best_target {
                best_target = arr;
                results.push((k, arr));
            }
        }

        results
            .into_iter()
            .filter_map(|(k, _)| self.reconstruct(q, k, &target_walk))
            .collect()
    }

    /// Plusieurs départs successifs : relance la recherche juste après le départ
    /// du trajet le plus rapide précédent. Renvoie au plus `n` trajets, chacun
    /// étant le plus rapide (en heure d'arrivée) pour son heure de départ.
    pub fn successive(&mut self, q: &Query, avoid: &Avoid, n: usize) -> Vec<Journey> {
        let mut out: Vec<Journey> = Vec::new();
        let mut q = q.clone();
        while out.len() < n {
            let Some(j) = self
                .route(&q, avoid)
                .into_iter()
                .min_by_key(|j| (j.arrive, j.transfers))
            else {
                break;
            };
            q.depart = j.depart + 1;
            if out.last().is_some_and(|p: &Journey| p.arrive == j.arrive) {
                continue;
            }
            out.push(j);
        }
        out
    }

    /// Correspondances à pied depuis les arrêts atteints par un véhicule dans ce tour.
    fn relax_transfers(&mut self, k: usize, avoid: &Avoid) {
        let tt = self.tt;
        let sources: Vec<usize> = (0..tt.n_stops()).filter(|&s| self.marked.get(s)).collect();
        for s in sources {
            let t0 = self.ride[k][s];
            if t0 == UNREACHED {
                continue;
            }
            for tr in tt.transfers_from(s) {
                let to = tr.to as usize;
                if avoid.stop_avoided(to) {
                    continue;
                }
                let t = t0 + tr.minutes;
                if t < self.best[to] && t < self.walk[k][to] {
                    self.walk[k][to] = t;
                    self.walk_label[k][to] = WalkLabel {
                        from: s as u32,
                        minutes: tr.minutes,
                    };
                    self.best[to] = t;
                    self.marked.set(to);
                }
            }
        }
    }

    fn reconstruct(&self, q: &Query, k: usize, target_walk: &[Option<u32>]) -> Option<Journey> {
        let tt = self.tt;
        // Meilleur arrêt d'arrivée pour ce tour.
        let (mut s, egress, arrive) = q
            .targets
            .iter()
            .filter_map(|&(s, _)| {
                let w = target_walk[s as usize]?;
                let t = self.tau(k, s as usize);
                (t != UNREACHED).then_some((s as usize, w, t + w))
            })
            .min_by_key(|x| x.2)?;
        let mut legs = vec![Leg::Egress {
            from: s as u32,
            minutes: egress,
        }];
        let mut round = k;
        loop {
            // L'arrêt a pu être atteint lors d'un tour antérieur.
            while self.tau(round, s) == UNREACHED {
                round = round.checked_sub(1)?;
            }
            // Arrivée à pied ?
            if self.walk[round][s] < self.ride[round][s] {
                let w = self.walk_label[round][s];
                legs.push(Leg::Walk {
                    from: w.from,
                    to: s as u32,
                    minutes: w.minutes,
                });
                s = w.from as usize;
            }
            match self.ride_label[round][s] {
                RideLabel::None => return None,
                RideLabel::Origin { walk } => {
                    legs.push(Leg::Access {
                        to: s as u32,
                        minutes: walk,
                    });
                    break;
                }
                RideLabel::Ride {
                    route,
                    trip,
                    day_offset,
                    board_pos,
                    alight_pos,
                } => {
                    let r = route as usize;
                    let stops = tt.route_stops(r);
                    let shift = day_offset as i32 * 1440;
                    let t = |v: u16| (v as i32 + shift).max(0) as u32;
                    legs.push(Leg::Ride {
                        route,
                        trip,
                        day_offset,
                        from: stops[board_pos as usize],
                        to: stops[alight_pos as usize],
                        board_pos,
                        alight_pos,
                        depart: t(tt.departures[tt.time_index(r, trip as usize, board_pos as usize)]),
                        arrive: t(tt.arrivals[tt.time_index(r, trip as usize, alight_pos as usize)]),
                    });
                    s = stops[board_pos as usize] as usize;
                    round -= 1;
                }
            }
        }
        legs.reverse();
        let first_ride_dep = legs.iter().find_map(|l| match l {
            Leg::Ride { depart, .. } => Some(*depart),
            _ => None,
        });
        // Départ au plus tard : juste à temps pour le premier véhicule.
        let depart = match first_ride_dep {
            Some(d) => {
                let before: u32 = legs
                    .iter()
                    .take_while(|l| !matches!(l, Leg::Ride { .. }))
                    .map(|l| match l {
                        Leg::Access { minutes, .. } | Leg::Walk { minutes, .. } => *minutes,
                        _ => 0,
                    })
                    .sum();
                d.saturating_sub(before).max(q.depart)
            }
            None => q.depart,
        };
        let n_rides = legs
            .iter()
            .filter(|l| matches!(l, Leg::Ride { .. }))
            .count() as u32;
        Some(Journey {
            legs,
            depart,
            arrive,
            transfers: n_rides.saturating_sub(1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{AlignedBytes, StopRoute, TimetableData, Transfer};

    /// Petit réseau construit à la main :
    ///
    /// ```text
    /// route 0 (ligne 0, métro) : A(0) -> B(1) -> C(2)      départs 8h00, 8h10
    /// route 1 (ligne 1, RER)   : B(1) -> D(3)              départs 8h06, 8h20
    /// route 2 (ligne 2, bus)   : A(0) -> D(3)              départ 8h01, arrivée 8h40
    /// correspondance C(2) -> E(4) à pied, 3 min ; route 3 (ligne 0) : E(4) -> D(3)  8h20 -> 8h25
    /// route 4 (ligne 3, nuit, Transilien) : A(0) -> D(3)  24h30 -> 25h00 (jour de service précédent)
    /// ```
    fn network() -> AlignedBytes {
        let mut d = TimetableData {
            start_day: 0,
            num_days: 3,
            ..Default::default()
        };
        d.stop_station = vec![0, 1, 2, 3, 4];
        type Trips = Vec<Vec<(u16, u16)>>;
        let routes: Vec<(u32, Vec<u32>, Trips)> = vec![
            (
                0,
                vec![0, 1, 2],
                vec![
                    vec![(480, 480), (484, 485), (490, 490)],
                    vec![(490, 490), (494, 495), (500, 500)],
                ],
            ),
            (
                1,
                vec![1, 3],
                vec![vec![(486, 486), (496, 496)], vec![(500, 500), (510, 510)]],
            ),
            (2, vec![0, 3], vec![vec![(481, 481), (520, 520)]]),
            (0, vec![4, 3], vec![vec![(500, 500), (505, 505)]]),
            (3, vec![0, 3], vec![vec![(1470, 1470), (1500, 1500)]]),
        ];
        d.route_stops_idx.push(0);
        d.route_trips_idx.push(0);
        d.route_times_idx.push(0);
        let mut by_stop = vec![Vec::new(); 5];
        for (r, (line, stops, trips)) in routes.iter().enumerate() {
            d.route_line.push(*line);
            for (p, &s) in stops.iter().enumerate() {
                by_stop[s as usize].push(StopRoute {
                    route: r as u32,
                    pos: p as u32,
                });
            }
            d.route_stops.extend(stops);
            for t in trips {
                d.trip_calendar.push(0);
                for &(a, b) in t {
                    d.arrivals.push(a);
                    d.departures.push(b);
                }
            }
            d.route_stops_idx.push(d.route_stops.len() as u32);
            d.route_trips_idx.push(d.trip_calendar.len() as u32);
            d.route_times_idx.push(d.arrivals.len() as u32);
        }
        d.stop_routes_idx.push(0);
        for v in by_stop {
            d.stop_routes.extend(v);
            d.stop_routes_idx.push(d.stop_routes.len() as u32);
        }
        d.transfers_idx = vec![0, 0, 0, 1, 1, 1];
        d.transfers = vec![Transfer { to: 4, minutes: 3 }];
        d.calendars = vec![0b111];
        d.line_mode = vec![
            Mode::Metro as u32,
            Mode::Rer as u32,
            Mode::Bus as u32,
            Mode::Transilien as u32,
        ];
        AlignedBytes::new(&d.to_bytes())
    }

    fn q(from: u32, to: u32, depart: u32) -> Query {
        Query {
            origins: vec![(from, 0)],
            targets: vec![(to, 0)],
            day: 1,
            depart,
            max_transfers: 3,
        }
    }

    #[test]
    fn plus_rapide_et_moins_de_correspondances() {
        let b = network();
        let tt = Timetable::from_bytes(b.as_bytes()).unwrap();
        let mut r = Raptor::new(&tt);
        let res = r.route(&q(0, 3, 479), &Avoid::none(&tt));
        // Direct en bus (arrivée 8h40) puis métro + RER (arrivée 8h16).
        assert_eq!(res.len(), 2);
        assert_eq!((res[0].transfers, res[0].arrive), (0, 520));
        assert_eq!((res[1].transfers, res[1].arrive), (1, 496));
        assert_eq!(res[1].depart, 480);
    }

    #[test]
    fn eviter_une_ligne_ou_un_mode() {
        let b = network();
        let tt = Timetable::from_bytes(b.as_bytes()).unwrap();
        let mut r = Raptor::new(&tt);
        // Sans le RER : métro jusqu'à C, marche vers E, métro jusqu'à D (8h25).
        let res = r.route(&q(0, 3, 479), &Avoid::new(&tt, &[1], &[], &[]));
        let best = res.iter().min_by_key(|j| j.arrive).unwrap();
        assert_eq!(best.arrive, 505);
        assert!(best.legs.iter().any(|l| matches!(
            l,
            Leg::Walk {
                from: 2,
                to: 4,
                minutes: 3
            }
        )));
        // Sans bus, RER ni Transilien (course de nuit) : plus de trajet direct.
        let res = r.route(
            &q(0, 3, 479),
            &Avoid::new(&tt, &[1], &[Mode::Bus, Mode::Transilien], &[]),
        );
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].arrive, 505);
    }

    #[test]
    fn eviter_une_gare() {
        let b = network();
        let tt = Timetable::from_bytes(b.as_bytes()).unwrap();
        let mut r = Raptor::new(&tt);
        // Gare B (station 1) évitée : on ne peut plus changer pour le RER.
        let res = r.route(&q(0, 3, 479), &Avoid::new(&tt, &[], &[], &[1]));
        assert!(res.iter().all(|j| j.arrive != 496));
        assert_eq!(res.iter().map(|j| j.arrive).min(), Some(505));
    }

    #[test]
    fn trajet_direct_uniquement() {
        let b = network();
        let tt = Timetable::from_bytes(b.as_bytes()).unwrap();
        let mut r = Raptor::new(&tt);
        let mut query = q(0, 3, 479);
        query.max_transfers = 0;
        let res = r.route(&query, &Avoid::none(&tt));
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].arrive, 520);
    }

    #[test]
    fn course_apres_minuit_du_jour_precedent() {
        let b = network();
        let tt = Timetable::from_bytes(b.as_bytes()).unwrap();
        let mut r = Raptor::new(&tt);
        // À 0h20 le jour 1, la course de nuit du jour 0 part à 0h30 (24h30).
        let res = r.route(&q(0, 3, 20), &Avoid::none(&tt));
        let j = &res[0];
        assert_eq!(j.arrive, 60);
        assert!(matches!(
            j.legs[1],
            Leg::Ride {
                day_offset: -1,
                depart: 30,
                ..
            }
        ));
    }

    #[test]
    fn departs_successifs() {
        let b = network();
        let tt = Timetable::from_bytes(b.as_bytes()).unwrap();
        let mut r = Raptor::new(&tt);
        let res = r.successive(&q(0, 3, 479), &Avoid::none(&tt), 3);
        let arrivals: Vec<u32> = res.iter().map(|j| j.arrive).collect();
        // 8h16 (métro 8h00 + RER 8h06), 8h30 (métro 8h10 + RER 8h20), puis la course de nuit.
        assert_eq!(arrivals, vec![496, 510, 1500]);
    }

    #[test]
    fn rien_apres_le_dernier_depart() {
        let b = network();
        let tt = Timetable::from_bytes(b.as_bytes()).unwrap();
        let mut r = Raptor::new(&tt);
        assert!(r.route(&q(1, 0, 600), &Avoid::none(&tt)).is_empty());
    }
}
