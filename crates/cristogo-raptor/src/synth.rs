//! Réseaux synthétiques pseudo-aléatoires, pour les tests croisés et les mesures.

use crate::format::{Mode, StopRoute, TimetableData, Transfer};

/// Générateur xorshift64*, déterministe et sans dépendance.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Entier dans `lo..hi`.
    pub fn range(&mut self, lo: u32, hi: u32) -> u32 {
        lo + (self.next_u64() % (hi - lo) as u64) as u32
    }
}

pub struct Params {
    pub stops: u32,
    pub routes: u32,
    pub stops_per_route: (u32, u32),
    pub trips_per_route: (u32, u32),
    pub transfers_per_stop: u32,
    pub days: u32,
}

/// Réseau aléatoire valide : courses sans dépassement, horaires croissants.
pub fn network(p: &Params, seed: u64) -> TimetableData {
    let mut rng = Rng::new(seed);
    let n = p.stops as usize;
    let mut d = TimetableData {
        start_day: 0,
        num_days: p.days,
        ..Default::default()
    };
    d.stop_station = (0..p.stops).collect();
    d.calendars = vec![
        (1 << p.days) - 1,
        0b0101_0101_0101_0101 & ((1 << p.days) - 1),
        0b1,
    ];
    d.line_mode = (0..p.routes)
        .map(|i| Mode::ALL[(i % 7) as usize] as u32)
        .collect();
    d.route_stops_idx.push(0);
    d.route_trips_idx.push(0);
    d.route_times_idx.push(0);
    let mut by_stop: Vec<Vec<StopRoute>> = vec![Vec::new(); n];
    for r in 0..p.routes {
        let len = rng
            .range(p.stops_per_route.0, p.stops_per_route.1 + 1)
            .min(p.stops);
        let mut stops: Vec<u32> = Vec::with_capacity(len as usize);
        while stops.len() < len as usize {
            let s = rng.range(0, p.stops);
            if !stops.contains(&s) {
                stops.push(s);
            }
        }
        let hops: Vec<u16> = (1..len).map(|_| rng.range(1, 6) as u16).collect();
        let dwell: Vec<u16> = (0..len).map(|_| rng.range(0, 2) as u16).collect();
        let n_trips = rng.range(p.trips_per_route.0, p.trips_per_route.1 + 1);
        let mut start = rng.range(300, 600) as u16;
        let headway = rng.range(3, 30) as u16;
        for _ in 0..n_trips {
            let mut t = start;
            for i in 0..len as usize {
                if i > 0 {
                    t += hops[i - 1];
                }
                d.arrivals.push(t);
                t += dwell[i];
                d.departures.push(t);
            }
            d.trip_calendar.push(rng.range(0, 3));
            start += headway;
        }
        for (pos, &s) in stops.iter().enumerate() {
            by_stop[s as usize].push(StopRoute {
                route: r,
                pos: pos as u32,
            });
        }
        d.route_line.push(r);
        d.route_stops.extend(&stops);
        d.route_stops_idx.push(d.route_stops.len() as u32);
        d.route_trips_idx.push(d.trip_calendar.len() as u32);
        d.route_times_idx.push(d.arrivals.len() as u32);
    }
    d.stop_routes_idx.push(0);
    for v in by_stop {
        d.stop_routes.extend(v);
        d.stop_routes_idx.push(d.stop_routes.len() as u32);
    }
    d.transfers_idx.push(0);
    for s in 0..p.stops {
        let mut v: Vec<Transfer> = Vec::new();
        for _ in 0..p.transfers_per_stop {
            let to = rng.range(0, p.stops);
            if to != s && !v.iter().any(|t| t.to == to) {
                v.push(Transfer {
                    to,
                    minutes: rng.range(1, 8),
                });
            }
        }
        v.sort_by_key(|t| t.to);
        d.transfers.extend(v);
        d.transfers_idx.push(d.transfers.len() as u32);
    }
    d
}
