//! Construction complète sur un petit GTFS d'exemple (tests/fixtures/mini).

use chrono::NaiveDate;
use cristogo_builder::{Options, run};
use cristogo_raptor::format::AlignedBytes;
use cristogo_raptor::{Mode, Timetable};
use rusqlite::Connection;
use std::path::PathBuf;

fn build() -> (tempfile::TempDir, cristogo_builder::build::Model) {
    let dir = tempfile::tempdir().unwrap();
    let opts = Options {
        gtfs: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mini"),
        out: dir.path().to_path_buf(),
        start: NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(), // un lundi
        days: 14,
        zstd_level: 3,
    };
    let model = run(&opts).unwrap();
    (dir, model)
}

fn load(dir: &tempfile::TempDir, name: &str) -> AlignedBytes {
    AlignedBytes::new(&std::fs::read(dir.path().join(name)).unwrap())
}

#[test]
fn fichiers_produits() {
    let (dir, _) = build();
    for f in [
        "network.sqlite",
        "network.sqlite.zst",
        "timetable.bin",
        "timetable.bin.zst",
        "manifest.json",
        "rapport.md",
    ] {
        assert!(dir.path().join(f).exists(), "{f} manquant");
    }
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.path().join("manifest.json")).unwrap())
            .unwrap();
    assert_eq!(manifest["files"].as_array().unwrap().len(), 2);
    assert_eq!(manifest["service_start"], "2026-12-14");
}

#[test]
fn lignes_et_paquets() {
    let (_, m) = build();
    let line = |sn: &str| {
        m.lines
            .iter()
            .find(|l| l.short_name == sn && !l.replacement)
            .unwrap()
    };
    assert_eq!(line("1").mode, Mode::Metro);
    assert_eq!(line("A").mode, Mode::Rer);
    assert_eq!(line("P").mode, Mode::Transilien);
    assert_eq!(line("38").mode, Mode::Bus);
    assert!(!line("38").replacement);
    let bus_a = m
        .lines
        .iter()
        .find(|l| l.short_name == "A" && l.mode == Mode::Bus)
        .unwrap();
    assert!(bus_a.replacement, "bus de remplacement du RER A");
    assert!(
        m.lines.iter().all(|l| l.short_name != "V1"),
        "type de ligne non pris en charge ignoré"
    );
}

#[test]
fn gares_regroupees_et_hors_navigo() {
    let (_, m) = build();
    let chatelet: Vec<_> = m
        .stations
        .iter()
        .filter(|s| s.name.starts_with("Ch") && s.name.contains("telet"))
        .collect();
    assert_eq!(
        chatelet.len(),
        1,
        "Châtelet métro et RER forment une seule gare"
    );
    assert_eq!(
        chatelet[0].lines.len(),
        3,
        "métro 1, RER A et bus de remplacement"
    );
    let gare = |n: &str| m.stations.iter().find(|s| s.name == n).unwrap();
    assert!(
        !gare("Château-Thierry").navigo,
        "forcée hors forfait malgré sa zone 5"
    );
    assert!(gare("Meaux").navigo);
    assert!(gare("Gare de l'Est").navigo);
    assert!(
        gare("Versailles Château").navigo,
        "un arrêt de bus n'est jamais marqué hors forfait"
    );
}

#[test]
fn paquet_horaires() {
    let (dir, m) = build();
    let bytes = load(&dir, "timetable.bin");
    let tt = Timetable::from_bytes(bytes.as_bytes()).unwrap();
    let rer_a = m
        .lines
        .iter()
        .position(|l| l.short_name == "A" && l.mode == Mode::Rer)
        .unwrap() as u32;
    let metro = m.lines.iter().position(|l| l.short_name == "1").unwrap() as u32;

    // La course rapide double la lente : deux routes distinctes pour le RER A.
    let rer_routes: Vec<usize> = (0..tt.n_routes())
        .filter(|&r| tt.route_line[r] == rer_a)
        .collect();
    assert_eq!(rer_routes.len(), 2);
    // La course de 2025 hors fenêtre est écartée (sinon une 3e route à 2 arrêts existerait).
    assert!(rer_routes.iter().all(|&r| tt.route_stops(r).len() == 3));

    // Métro : m1_a et m1_a_we fusionnées (semaine + week-end), m1_b interpolée.
    let r = (0..tt.n_routes())
        .find(|&r| tt.route_line[r] == metro)
        .unwrap();
    assert_eq!(tt.route_n_trips(r), 2);
    assert!(tt.trip_runs(r, 0, 0), "lundi");
    assert!(tt.trip_runs(r, 0, 5), "samedi");
    assert!(!tt.trip_runs(r, 1, 5), "m1_b ne circule pas le samedi");
    assert!(!tt.trip_runs(r, 1, 11), "m1_b supprimée le 25 décembre");
    assert!(
        tt.trip_runs(r, 0, 11),
        "service du week-end ajouté le 25 décembre"
    );
    assert_eq!(
        tt.departures[tt.time_index(r, 0, 1)],
        8 * 60 + 5,
        "08:04:30 arrondi à 08:05"
    );
    assert_eq!(
        tt.arrivals[tt.time_index(r, 1, 1)],
        8 * 60 + 10,
        "heure interpolée"
    );

    // Correspondance Châtelet métro -> RER : 5 minutes (transfers.txt).
    let chat_m = (0..tt.n_stops())
        .find(|&s| {
            tt.routes_at(s)
                .iter()
                .any(|sr| sr.route as usize == r && sr.pos == 0)
        })
        .unwrap();
    let t = tt.transfers_from(chat_m);
    assert!(t.iter().any(|t| t.minutes == 5));

    // Tous les bus sont dans le paquet, banlieue comprise.
    let bus = m.lines.iter().position(|l| l.short_name == "9999").unwrap() as u32;
    assert!((0..tt.n_routes()).any(|r| tt.route_line[r] == bus));
}

#[test]
fn recherche_sans_accents() {
    let (dir, _) = build();
    let db = Connection::open(dir.path().join("network.sqlite")).unwrap();
    let names: Vec<String> = db
        .prepare("SELECT s.name FROM stations_fts f JOIN stations s ON s.station_idx = f.rowid WHERE stations_fts MATCH ?1")
        .unwrap()
        .query_map(["chateau*"], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(names.contains(&"Château-Thierry".to_string()), "{names:?}");
    assert!(
        names.contains(&"Versailles Château".to_string()),
        "{names:?}"
    );
    let shapes: i64 = db
        .query_row("SELECT count(*) FROM line_shapes", [], |r| r.get(0))
        .unwrap();
    assert!(shapes >= 5);
}
