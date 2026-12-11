//! Mesure du temps de calcul sur un vrai paquet horaires.
//!
//! ```text
//! cargo run --release -p cristogo-raptor --example mesure -- out/timetable-base.bin [requêtes]
//! ```
//!
//! Tire des couples d'arrêts au hasard (graine fixe), entre 6 h et 21 h sur les
//! jours du paquet, et affiche les temps médian, 95e centile et maximal, au
//! format Markdown pour être ajoutés au rapport.

use cristogo_raptor::format::AlignedBytes;
use cristogo_raptor::synth::Rng;
use cristogo_raptor::{Avoid, Query, Raptor, Timetable};
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("chemin du paquet horaires");
    let n: usize = args
        .next()
        .map_or(500, |s| s.parse().expect("nombre de requêtes"));
    let bytes = AlignedBytes::new(&std::fs::read(&path).expect("lecture du paquet"));
    let t0 = Instant::now();
    let tt = Timetable::from_bytes(bytes.as_bytes()).expect("paquet invalide");
    let load = t0.elapsed();
    let mut raptor = Raptor::new(&tt);
    let avoid = Avoid::none(&tt);
    let mut rng = Rng::new(42);
    let mut times = Vec::with_capacity(n);
    let mut found = 0;
    for _ in 0..n {
        let q = Query {
            origins: vec![(rng.range(0, tt.n_stops() as u32), 0)],
            targets: vec![(rng.range(0, tt.n_stops() as u32), 0)],
            day: rng.range(0, tt.header.num_days.min(7)),
            depart: rng.range(6 * 60, 21 * 60),
            max_transfers: 4,
        };
        let t = Instant::now();
        let res = raptor.route(&q, &avoid);
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        found += !res.is_empty() as usize;
    }
    times.sort_by(f64::total_cmp);
    let pct = |p: f64| times[((times.len() - 1) as f64 * p) as usize];
    println!(
        "### Calcul d'itinéraire : {}\n",
        path.rsplit('/').next().unwrap_or(&path)
    );
    println!(
        "{} arrêts, {} routes, {} horaires. Lecture du paquet : {:.1} ms.\n",
        tt.n_stops(),
        tt.n_routes(),
        tt.arrivals.len(),
        load.as_secs_f64() * 1000.0
    );
    println!("| Requêtes | Avec trajet | Médiane | 95e centile | Maximum |\n|---|---|---|---|---|");
    println!(
        "| {n} | {found} | {:.1} ms | {:.1} ms | {:.1} ms |",
        pct(0.5),
        pct(0.95),
        pct(1.0)
    );
    println!(
        "\nMesuré sur la machine de construction (PC ou runner GitHub), pas sur un téléphone."
    );
}
