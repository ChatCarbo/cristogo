//! Mesures criterion sur un réseau synthétique de la taille du paquet de base.

use cristogo_raptor::format::AlignedBytes;
use cristogo_raptor::synth::{Params, Rng, network};
use cristogo_raptor::{Avoid, Mode, Query, Raptor, Timetable};
use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn bench(c: &mut Criterion) {
    let params = Params {
        stops: 12_000,
        routes: 1_500,
        stops_per_route: (8, 40),
        trips_per_route: (20, 120),
        transfers_per_stop: 3,
        days: 14,
    };
    let bytes = AlignedBytes::new(&network(&params, 7).to_bytes());
    let tt = Timetable::from_bytes(bytes.as_bytes()).unwrap();
    let mut raptor = Raptor::new(&tt);
    let none = Avoid::none(&tt);
    let avoid = Avoid::new(&tt, &[1, 2, 3], &[Mode::Bus], &[10, 20]);
    let mut rng = Rng::new(1);
    let queries: Vec<Query> = (0..64)
        .map(|_| Query {
            origins: vec![(rng.range(0, params.stops), 0)],
            targets: vec![(rng.range(0, params.stops), 0)],
            day: 1,
            depart: rng.range(400, 700),
            max_transfers: 4,
        })
        .collect();
    let mut i = 0;
    c.bench_function("raptor_synthetique_12k_arrets", |b| {
        b.iter(|| {
            i = (i + 1) % queries.len();
            black_box(raptor.route(&queries[i], &none))
        })
    });
    c.bench_function("raptor_synthetique_avec_evitements", |b| {
        b.iter(|| {
            i = (i + 1) % queries.len();
            black_box(raptor.route(&queries[i], &avoid))
        })
    });
}

criterion_group!(benches, bench);
criterion_main!(benches);
