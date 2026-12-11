//! Test croisé : RAPTOR comparé à une relaxation exhaustive sur des réseaux aléatoires.

#![allow(clippy::needless_range_loop)]

use cristogo_raptor::format::AlignedBytes;
use cristogo_raptor::synth::{Params, Rng, network};
use cristogo_raptor::{Avoid, Leg, Query, Raptor, Timetable};

const INF: u32 = u32::MAX;

/// Heure d'arrivée au plus tôt par relaxation jusqu'à stabilité (même modèle que
/// RAPTOR : pas deux correspondances à pied d'affilée).
fn brute_force(tt: &Timetable, q: &Query) -> u32 {
    let n = tt.n_stops();
    let mut veh = vec![INF; n];
    for &(s, w) in &q.origins {
        veh[s as usize] = veh[s as usize].min(q.depart + w);
    }
    loop {
        let mut any = veh.clone();
        for s in 0..n {
            if veh[s] != INF {
                for t in tt.transfers_from(s) {
                    any[t.to as usize] = any[t.to as usize].min(veh[s] + t.minutes);
                }
            }
        }
        let mut changed = false;
        for r in 0..tt.n_routes() {
            let stops = tt.route_stops(r);
            for k in 0..tt.route_n_trips(r) {
                for (off, day) in [(-1440i64, q.day.wrapping_sub(1)), (0, q.day)] {
                    if day >= tt.header.num_days || !tt.trip_runs(r, k, day) {
                        continue;
                    }
                    let mut boarded = false;
                    for p in 0..stops.len() {
                        let s = stops[p] as usize;
                        if boarded {
                            let a = tt.arrivals[tt.time_index(r, k, p)] as i64 + off;
                            if a >= 0 && (a as u32) < veh[s] {
                                veh[s] = a as u32;
                                changed = true;
                            }
                        }
                        let d = tt.departures[tt.time_index(r, k, p)] as i64 + off;
                        if any[s] != INF && any[s] as i64 <= d {
                            boarded = true;
                        }
                    }
                }
            }
        }
        if !changed {
            return q
                .targets
                .iter()
                .map(|&(t, w)| any[t as usize].saturating_add(w))
                .min()
                .unwrap();
        }
    }
}

fn check_journey(tt: &Timetable, q: &Query, j: &cristogo_raptor::Journey) {
    let mut t = q.depart;
    let mut last_stop = None;
    for leg in &j.legs {
        match *leg {
            Leg::Access { to, minutes } => {
                assert!(q.origins.contains(&(to, minutes)));
                t += minutes;
                last_stop = Some(to);
            }
            Leg::Walk { from, to, minutes } => {
                assert_eq!(Some(from), last_stop);
                assert!(
                    tt.transfers_from(from as usize)
                        .iter()
                        .any(|x| x.to == to && x.minutes == minutes)
                );
                t += minutes;
                last_stop = Some(to);
            }
            Leg::Ride {
                from,
                to,
                depart,
                arrive,
                ..
            } => {
                assert_eq!(Some(from), last_stop);
                assert!(depart >= t, "montée avant d'être arrivé à l'arrêt");
                assert!(arrive >= depart);
                t = arrive;
                last_stop = Some(to);
            }
            Leg::Egress { from, minutes } => {
                assert_eq!(Some(from), last_stop);
                t += minutes;
            }
        }
    }
    assert_eq!(t, j.arrive);
}

#[test]
fn raptor_egale_la_relaxation() {
    let params = Params {
        stops: 60,
        routes: 25,
        stops_per_route: (3, 8),
        trips_per_route: (1, 12),
        transfers_per_stop: 2,
        days: 3,
    };
    let mut checked = 0;
    for seed in 0..40 {
        let bytes = AlignedBytes::new(&network(&params, seed).to_bytes());
        let tt = Timetable::from_bytes(bytes.as_bytes()).unwrap();
        let mut raptor = Raptor::new(&tt);
        let mut rng = Rng::new(seed + 1000);
        for _ in 0..25 {
            let q = Query {
                origins: vec![
                    (rng.range(0, 60), rng.range(0, 5)),
                    (rng.range(0, 60), rng.range(0, 5)),
                ],
                targets: vec![(rng.range(0, 60), rng.range(0, 5))],
                day: 1,
                depart: rng.range(250, 700),
                max_transfers: 20,
            };
            let expected = brute_force(&tt, &q);
            let res = raptor.route(&q, &Avoid::none(&tt));
            let got = res.iter().map(|j| j.arrive).min().unwrap_or(INF);
            assert_eq!(got, expected, "graine {seed}, requête {q:?}");
            for j in &res {
                check_journey(&tt, &q, j);
            }
            // Front de Pareto : plus de correspondances => arrivée strictement plus tôt.
            for w in res.windows(2) {
                assert!(w[1].transfers > w[0].transfers && w[1].arrive < w[0].arrive);
            }
            checked += (expected != INF) as u32;
        }
    }
    assert!(
        checked > 200,
        "trop peu de requêtes avec solution : {checked}"
    );
}
