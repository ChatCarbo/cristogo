//! Transformation du GTFS en modèle CristoGo : lignes, gares regroupées,
//! paquets horaires (base et complet).

use crate::classify::{in_paris, is_navigo_zone, mode_of};
use crate::gtfs::{Gtfs, StopTime};
use chrono::NaiveDate;
use cristogo_raptor::format::{MAX_DAYS, StopRoute, Transfer};
use cristogo_raptor::{Mode, TimetableData};
use std::collections::HashMap;

/// Vitesse de marche pour les correspondances : 4,5 km/h.
pub const WALK_M_PER_MIN: f64 = 75.0;
/// Facteur appliqué à la distance à vol d'oiseau pour estimer la marche réelle.
pub const DETOUR: f64 = 1.3;
/// Deux zones d'arrêt de même nom à moins de cette distance forment une seule gare.
pub const MERGE_RADIUS_M: f64 = 400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    Base,
    Full,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub gtfs_route: u32,
    pub line_id: String,
    pub short_name: String,
    pub long_name: String,
    pub mode: Mode,
    pub color: u32,
    pub text_color: u32,
    pub in_base: bool,
    pub agency: String,
}

#[derive(Debug, Clone)]
pub struct Station {
    pub stop_id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub navigo: bool,
    pub in_base: bool,
    pub lines: Vec<u32>,
}

/// Une suite d'arrêts (`stop` GTFS) parcourue par au moins une course, avec son tracé.
#[derive(Debug, Clone)]
pub struct Pattern {
    pub line: u32,
    pub stops: Vec<u32>,
    pub shape: Option<u32>,
}

pub struct Model {
    pub lines: Vec<Line>,
    pub stations: Vec<Station>,
    pub patterns: Vec<Pattern>,
    pub base: TimetableData,
    pub full: TimetableData,
    pub stats: Stats,
}

#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub ignored_route_types: HashMap<u32, usize>,
    pub trips_total: usize,
    pub trips_in_window: usize,
    pub trips_merged: usize,
    pub interpolated_times: usize,
    pub gtfs_transfers_kept: usize,
    pub station_transfers_added: usize,
}

pub fn distance_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    let r = 6_371_000.0;
    let (la1, la2) = (a.0.to_radians(), b.0.to_radians());
    let dla = la2 - la1;
    let dlo = (b.1 - a.1).to_radians();
    let h = (dla / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlo / 2.0).sin().powi(2);
    2.0 * r * h.sqrt().asin()
}

pub fn walk_minutes(dist_m: f64) -> u32 {
    ((dist_m * DETOUR / WALK_M_PER_MIN).ceil() as u32).max(1)
}

fn normalize_name(s: &str) -> String {
    s.chars()
        .filter_map(|c| {
            let c = match c {
                'à' | 'â' | 'ä' | 'À' | 'Â' => 'a',
                'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => 'e',
                'î' | 'ï' | 'Î' => 'i',
                'ô' | 'ö' | 'Ô' => 'o',
                'ù' | 'û' | 'ü' | 'Û' => 'u',
                'ç' | 'Ç' => 'c',
                c => c,
            };
            c.is_alphanumeric().then(|| c.to_ascii_lowercase())
        })
        .collect()
}

/// Jours de service couverts par les paquets.
#[derive(Debug, Clone, Copy)]
pub struct Window {
    pub start: NaiveDate,
    pub days: u32,
}

impl Window {
    pub fn epoch_day(&self) -> u32 {
        (self.start - NaiveDate::from_ymd_opt(1970, 1, 1).unwrap()).num_days() as u32
    }
}

pub fn build(g: &Gtfs, window: Window) -> Model {
    assert!(window.days >= 1 && window.days <= MAX_DAYS);
    let mut stats = Stats {
        trips_total: g.trips.len(),
        ..Default::default()
    };

    // 1. Lignes prises en charge.
    let mut route_line: Vec<Option<u32>> = vec![None; g.routes.len()];
    let mut lines: Vec<Line> = Vec::new();
    for (i, r) in g.routes.iter().enumerate() {
        let agency = g
            .agencies
            .get(&r.agency_id)
            .map(|a| a.name.clone())
            .unwrap_or_default();
        match mode_of(r, &agency) {
            None => *stats.ignored_route_types.entry(r.route_type).or_default() += 1,
            Some(mode) => {
                route_line[i] = Some(lines.len() as u32);
                lines.push(Line {
                    gtfs_route: i as u32,
                    line_id: r.id.clone(),
                    short_name: r.short_name.clone(),
                    long_name: r.long_name.clone(),
                    mode,
                    color: r.color,
                    text_color: r.text_color,
                    in_base: mode != Mode::Bus,
                    agency,
                });
            }
        }
    }

    // 2. Calendriers : bits des jours de la fenêtre.
    let dates: Vec<NaiveDate> = (0..window.days)
        .map(|d| window.start + chrono::Days::new(d as u64))
        .collect();
    let service_bits: Vec<u32> = g
        .services
        .iter()
        .map(|s| {
            dates.iter().enumerate().fold(
                0u32,
                |acc, (i, &d)| if s.runs_on(d) { acc | 1 << i } else { acc },
            )
        })
        .collect();

    // 3. Horaires regroupés par course, triés, interpolés, en minutes.
    let mut sts: Vec<StopTime> = g
        .stop_times
        .iter()
        .copied()
        .filter(|st| {
            let t = &g.trips[st.trip as usize];
            route_line[t.route as usize].is_some() && service_bits[t.service as usize] != 0
        })
        .collect();
    sts.sort_unstable_by_key(|st| (st.trip, st.seq));

    struct TripTimes {
        line: u32,
        calendar: u32,
        shape: Option<u32>,
        stops: Vec<u32>,
        arr: Vec<u16>,
        dep: Vec<u16>,
    }
    let mut trips: Vec<TripTimes> = Vec::new();
    for chunk in sts.chunk_by(|a, b| a.trip == b.trip) {
        if chunk.len() < 2 {
            continue;
        }
        let t = &g.trips[chunk[0].trip as usize];
        let (arr, dep, n_interp) = times_in_minutes(chunk);
        stats.interpolated_times += n_interp;
        let Some((arr, dep)) = arr.zip(dep) else {
            continue;
        };
        trips.push(TripTimes {
            line: route_line[t.route as usize].unwrap(),
            calendar: service_bits[t.service as usize],
            shape: t.shape,
            stops: chunk.iter().map(|s| s.stop).collect(),
            arr,
            dep,
        });
    }
    drop(sts);
    stats.trips_in_window = trips.len();

    // 4. Gares : arrêt -> zone d'arrêt parente -> regroupement par nom et proximité.
    let stop_index: HashMap<&str, u32> = g
        .stops
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i as u32))
        .collect();
    let mut used_stop = vec![false; g.stops.len()];
    for t in &trips {
        for &s in &t.stops {
            used_stop[s as usize] = true;
        }
    }
    let parent_of = |s: u32| -> u32 {
        g.stops[s as usize]
            .parent
            .as_deref()
            .and_then(|p| stop_index.get(p).copied())
            .unwrap_or(s)
    };
    let mut area_station: HashMap<u32, u32> = HashMap::new();
    let mut stations: Vec<Station> = Vec::new();
    let mut by_name: HashMap<String, Vec<u32>> = HashMap::new();
    let mut stop_station = vec![u32::MAX; g.stops.len()];
    let mut areas: Vec<u32> = (0..g.stops.len() as u32)
        .filter(|&s| used_stop[s as usize])
        .map(parent_of)
        .collect();
    areas.sort_unstable();
    areas.dedup();
    for &a in &areas {
        let st = &g.stops[a as usize];
        let key = normalize_name(&st.name);
        let cands = by_name.entry(key).or_default();
        let found = cands.iter().copied().find(|&c| {
            distance_m(
                (stations[c as usize].lat, stations[c as usize].lon),
                (st.lat, st.lon),
            ) < MERGE_RADIUS_M
        });
        let idx = found.unwrap_or_else(|| {
            stations.push(Station {
                stop_id: st.id.clone(),
                name: st.name.clone(),
                lat: st.lat,
                lon: st.lon,
                navigo: false,
                in_base: false,
                lines: Vec::new(),
            });
            let i = stations.len() as u32 - 1;
            cands.push(i);
            i
        });
        area_station.insert(a, idx);
    }
    for s in 0..g.stops.len() as u32 {
        if used_stop[s as usize] {
            stop_station[s as usize] = area_station[&parent_of(s)];
        }
    }

    // 5. Lignes desservies par chaque gare ; bus parisiens dans le paquet de base.
    let mut station_lines: Vec<Vec<u32>> = vec![Vec::new(); stations.len()];
    for t in &trips {
        for &s in &t.stops {
            station_lines[stop_station[s as usize] as usize].push(t.line);
        }
        let l = &mut lines[t.line as usize];
        if l.mode == Mode::Bus && !l.in_base {
            l.in_base = t.stops.iter().any(|&s| {
                let st = &g.stops[s as usize];
                in_paris(st.lat, st.lon)
            });
        }
    }
    for (i, mut ls) in station_lines.into_iter().enumerate() {
        ls.sort_unstable();
        ls.dedup();
        stations[i].lines = ls;
    }

    // 6. Hors forfait Navigo : gare desservie uniquement par le train, sans zone 1 à 5.
    let mut station_zone = vec![false; stations.len()];
    for s in 0..g.stops.len() {
        if stop_station[s] != u32::MAX {
            let z = is_navigo_zone(&g.stops[s].zone_id)
                || g.stops[s]
                    .parent
                    .as_deref()
                    .and_then(|p| stop_index.get(p))
                    .is_some_and(|&p| is_navigo_zone(&g.stops[p as usize].zone_id));
            station_zone[stop_station[s] as usize] |= z;
        }
    }
    let any_zone = station_zone.iter().any(|&z| z);
    for (i, st) in stations.iter_mut().enumerate() {
        let train_only = st
            .lines
            .iter()
            .all(|&l| matches!(lines[l as usize].mode, Mode::Transilien | Mode::Ter));
        // Si le jeu ne renseigne aucune zone, on ne peut rien conclure : tout reste « Navigo ».
        st.navigo = !any_zone || !train_only || station_zone[i];
        st.in_base = st.lines.iter().any(|&l| lines[l as usize].in_base);
    }

    // 7. Motifs (pour les tracés) et paquets horaires.
    let mut pattern_ids: HashMap<(u32, &[u32]), u32> = HashMap::new();
    let mut patterns: Vec<Pattern> = Vec::new();
    for t in &trips {
        let n = patterns.len() as u32;
        let id = *pattern_ids.entry((t.line, &t.stops)).or_insert(n);
        if id == n {
            patterns.push(Pattern {
                line: t.line,
                stops: t.stops.clone(),
                shape: t.shape,
            });
        }
    }

    let make = |pkg: Package, stats: &mut Stats| -> TimetableData {
        let keep = |line: u32| pkg == Package::Full || lines[line as usize].in_base;
        let sel: Vec<&TripTimes> = trips.iter().filter(|t| keep(t.line)).collect();
        let input: Vec<RawTrip> = sel
            .iter()
            .map(|t| RawTrip {
                line: t.line,
                calendar: t.calendar,
                stops: &t.stops,
                arr: &t.arr,
                dep: &t.dep,
            })
            .collect();
        let line_mode = lines.iter().map(|l| l.mode as u32).collect();
        assemble(g, &input, &stop_station, line_mode, window, stats)
    };
    // Les statistiques décrivent le paquet complet.
    let base = make(Package::Base, &mut Stats::default());
    let full = make(Package::Full, &mut stats);

    Model {
        lines,
        stations,
        patterns,
        base,
        full,
        stats,
    }
}

/// Convertit les heures d'une course en minutes : interpolation des heures
/// manquantes, arrondi à la minute et heures croissantes le long de la course.
fn times_in_minutes(chunk: &[StopTime]) -> (Option<Vec<u16>>, Option<Vec<u16>>, usize) {
    let n = chunk.len();
    let mut arr: Vec<Option<u32>> = chunk.iter().map(|s| s.arr.or(s.dep)).collect();
    let mut dep: Vec<Option<u32>> = chunk.iter().map(|s| s.dep.or(s.arr)).collect();
    if arr[0].is_none() || arr[n - 1].is_none() {
        return (None, None, 0);
    }
    let mut interp = 0;
    let mut i = 0;
    while i < n {
        if arr[i].is_none() {
            let prev = i - 1;
            let next = (i..n).find(|&j| arr[j].is_some()).unwrap();
            let (a, b) = (dep[prev].unwrap() as f64, arr[next].unwrap() as f64);
            for k in i..next {
                let v = (a + (b - a) * (k - prev) as f64 / (next - prev) as f64).round() as u32;
                arr[k] = Some(v);
                dep[k] = Some(v);
                interp += 1;
            }
            i = next;
        }
        i += 1;
    }
    let to_min = |s: u32| ((s + 30) / 60).min(u16::MAX as u32) as u16;
    let mut a = Vec::with_capacity(n);
    let mut d = Vec::with_capacity(n);
    let mut last = 0u16;
    for k in 0..n {
        let ak = to_min(arr[k].unwrap()).max(last);
        let dk = to_min(dep[k].unwrap()).max(ak);
        a.push(ak);
        d.push(dk);
        last = dk;
    }
    (Some(a), Some(d), interp)
}

pub struct RawTrip<'a> {
    pub line: u32,
    pub calendar: u32,
    pub stops: &'a [u32],
    pub arr: &'a [u16],
    pub dep: &'a [u16],
}

/// Construit un paquet horaires à partir de courses déjà converties.
pub fn assemble(
    g: &Gtfs,
    trips: &[RawTrip],
    stop_station: &[u32],
    line_mode: Vec<u32>,
    window: Window,
    stats: &mut Stats,
) -> TimetableData {
    // Arrêts du paquet, indexés densément.
    let mut stop_map: HashMap<u32, u32> = HashMap::new();
    let mut stops: Vec<u32> = Vec::new();
    for t in trips {
        for &s in t.stops {
            stop_map.entry(s).or_insert_with(|| {
                stops.push(s);
                stops.len() as u32 - 1
            });
        }
    }

    // Courses identiques (même motif, mêmes heures) fusionnées : calendriers réunis.
    let mut groups: HashMap<(u32, &[u32]), Vec<usize>> = HashMap::new();
    for (i, t) in trips.iter().enumerate() {
        groups.entry((t.line, t.stops)).or_default().push(i);
    }
    let mut keys: Vec<_> = groups.keys().copied().collect();
    keys.sort_unstable();

    let mut calendars: Vec<u32> = Vec::new();
    let mut cal_idx: HashMap<u32, u32> = HashMap::new();
    let mut cal = |bits: u32| -> u32 {
        *cal_idx.entry(bits).or_insert_with(|| {
            calendars.push(bits);
            calendars.len() as u32 - 1
        })
    };

    let mut out = TimetableData {
        start_day: window.epoch_day(),
        num_days: window.days,
        line_mode,
        ..Default::default()
    };
    out.route_stops_idx.push(0);
    out.route_trips_idx.push(0);
    out.route_times_idx.push(0);

    for key in keys {
        let mut idxs = groups.remove(&key).unwrap();
        idxs.sort_by(|&a, &b| (trips[a].dep, trips[a].arr).cmp(&(trips[b].dep, trips[b].arr)));
        // Fusion des doublons.
        let mut merged: Vec<(usize, u32)> = Vec::new();
        for i in idxs {
            match merged.last_mut() {
                Some((j, bits))
                    if trips[*j].arr == trips[i].arr && trips[*j].dep == trips[i].dep =>
                {
                    *bits |= trips[i].calendar;
                    stats.trips_merged += 1;
                }
                _ => merged.push((i, trips[i].calendar)),
            }
        }
        // Découpage en routes sans dépassement (exigence de RAPTOR).
        let mut sub: Vec<Vec<(usize, u32)>> = Vec::new();
        for m in merged {
            let t = &trips[m.0];
            let slot = sub.iter_mut().find(|r| {
                let last = &trips[r.last().unwrap().0];
                (0..t.stops.len()).all(|p| t.arr[p] >= last.arr[p] && t.dep[p] >= last.dep[p])
            });
            match slot {
                Some(r) => r.push(m),
                None => sub.push(vec![m]),
            }
        }
        for r in sub {
            out.route_line.push(key.0);
            out.route_stops.extend(key.1.iter().map(|s| stop_map[s]));
            for &(i, bits) in &r {
                out.trip_calendar.push(cal(bits));
                out.arrivals.extend_from_slice(trips[i].arr);
                out.departures.extend_from_slice(trips[i].dep);
            }
            out.route_stops_idx.push(out.route_stops.len() as u32);
            out.route_trips_idx.push(out.trip_calendar.len() as u32);
            out.route_times_idx.push(out.arrivals.len() as u32);
        }
    }
    out.calendars = calendars;

    // Index arrêt -> routes.
    let n = stops.len();
    let mut by_stop: Vec<Vec<StopRoute>> = vec![Vec::new(); n];
    for r in 0..out.route_line.len() {
        let rs =
            &out.route_stops[out.route_stops_idx[r] as usize..out.route_stops_idx[r + 1] as usize];
        for (p, &s) in rs.iter().enumerate() {
            by_stop[s as usize].push(StopRoute {
                route: r as u32,
                pos: p as u32,
            });
        }
    }
    out.stop_routes_idx.push(0);
    for v in by_stop {
        out.stop_routes.extend(v);
        out.stop_routes_idx.push(out.stop_routes.len() as u32);
    }

    // Correspondances : transfers.txt + arrêts d'une même gare.
    let mut tr: Vec<HashMap<u32, u32>> = vec![HashMap::new(); n];
    let pos = |s: u32| (g.stops[s as usize].lat, g.stops[s as usize].lon);
    let add = |tr: &mut Vec<HashMap<u32, u32>>, a: u32, b: u32, m: u32| {
        if a != b {
            let e = tr[a as usize].entry(b).or_insert(m);
            *e = (*e).min(m);
        }
    };
    for t in &g.transfers {
        if let (Some(&a), Some(&b)) = (stop_map.get(&t.from), stop_map.get(&t.to)) {
            let m = match t.seconds {
                Some(s) => s.div_ceil(60).max(1),
                None => walk_minutes(distance_m(pos(t.from), pos(t.to))),
            };
            add(&mut tr, a, b, m);
            stats.gtfs_transfers_kept += 1;
        }
    }
    let mut by_station: HashMap<u32, Vec<u32>> = HashMap::new();
    for (i, &s) in stops.iter().enumerate() {
        by_station
            .entry(stop_station[s as usize])
            .or_default()
            .push(i as u32);
    }
    for members in by_station.values() {
        for &a in members {
            for &b in members {
                if a != b && !tr[a as usize].contains_key(&b) {
                    let m =
                        walk_minutes(distance_m(pos(stops[a as usize]), pos(stops[b as usize])));
                    add(&mut tr, a, b, m.max(2));
                    stats.station_transfers_added += 1;
                }
            }
        }
    }
    out.transfers_idx.push(0);
    for m in tr {
        let mut v: Vec<Transfer> = m
            .into_iter()
            .map(|(to, minutes)| Transfer { to, minutes })
            .collect();
        v.sort_unstable_by_key(|t| t.to);
        out.transfers.extend(v);
        out.transfers_idx.push(out.transfers.len() as u32);
    }
    out.stop_station = stops.iter().map(|&s| stop_station[s as usize]).collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_normalises() {
        assert_eq!(
            normalize_name("Gare de l'Est"),
            normalize_name("Gare de l’Est")
        );
        assert_eq!(normalize_name("Châtelet"), "chatelet");
    }

    #[test]
    fn marche() {
        // Châtelet -> Les Halles, environ 300 m.
        let d = distance_m((48.8584, 2.3470), (48.8621, 2.3464));
        assert!((380.0..440.0).contains(&d), "{d}");
        assert_eq!(walk_minutes(d), 8);
    }
}
