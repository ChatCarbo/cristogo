//! Rapport de mesures de l'étape 1 (`rapport.md`).

use crate::FileInfo;
use crate::build::{Model, Window};
use crate::gtfs::Gtfs;
use cristogo_raptor::Mode;
use std::fmt::Write;
use std::time::Duration;

fn mo(b: u64) -> String {
    format!("{:.2} Mo", b as f64 / 1_048_576.0)
}

pub fn render(g: &Gtfs, m: &Model, w: Window, files: &[FileInfo], elapsed: Duration) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Rapport cristogo-builder\n");
    let _ = writeln!(
        s,
        "Jours de service : {} jours à partir du {}. Durée de construction : {:.1} s.\n",
        w.days,
        w.start,
        elapsed.as_secs_f64()
    );

    let _ = writeln!(s, "## Tailles des paquets\n");
    let _ = writeln!(s, "| Fichier | Taille | Compressé (zstd) |\n|---|---|---|");
    for f in files {
        let _ = writeln!(
            s,
            "| {} | {} | {} |",
            f.name,
            mo(f.size),
            mo(f.compressed_size)
        );
    }

    let _ = writeln!(s, "\n## Contenu du GTFS\n");
    let _ = writeln!(
        s,
        "{} lignes, {} arrêts, {} courses, {} horaires. Courses circulant dans la fenêtre : {}.",
        g.routes.len(),
        g.stops.len(),
        m.stats.trips_total,
        g.stop_times.len(),
        m.stats.trips_in_window
    );
    if !m.stats.ignored_route_types.is_empty() {
        let _ = writeln!(
            s,
            "\nTypes de lignes ignorés (route_type : nombre) : {:?}",
            m.stats.ignored_route_types
        );
    }
    if g.has_frequencies {
        let _ = writeln!(
            s,
            "\n**Attention** : le jeu contient frequencies.txt, qui n'est pas encore pris en charge."
        );
    }

    let t = &m.timetable;
    let _ = writeln!(s, "\n## Paquet horaires\n");
    let _ = writeln!(s, "| | Nombre |\n|---|---|");
    for (label, n) in [
        ("Arrêts", t.stop_station.len()),
        ("Routes (motifs sans dépassement)", t.route_line.len()),
        ("Courses", t.trip_calendar.len()),
        ("Horaires", t.arrivals.len()),
        ("Correspondances", t.transfers.len()),
        ("Calendriers distincts", t.calendars.len()),
    ] {
        let _ = writeln!(s, "| {label} | {n} |");
    }
    let _ = writeln!(
        s,
        "\nCourses identiques fusionnées : {}. Heures interpolées : {}. Correspondances transfers.txt gardées : {}, ajoutées dans une même gare : {}.",
        m.stats.trips_merged,
        m.stats.interpolated_times,
        m.stats.gtfs_transfers_kept,
        m.stats.station_transfers_added
    );

    let _ = writeln!(s, "\n## Lignes par mode\n");
    let _ = writeln!(s, "| Mode | Lignes |\n|---|---|");
    for mode in Mode::ALL {
        let all = m.lines.iter().filter(|l| l.mode == mode).count();
        let _ = writeln!(s, "| {} | {all} |", mode.label());
    }

    let _ = writeln!(
        s,
        "\n## Lignes ferrées (RER, Transilien, TER, tram-train)\n"
    );
    let _ = writeln!(
        s,
        "| Nom | Nom long | Mode | Exploitant | Identifiant |\n|---|---|---|---|---|"
    );
    let route_type = |l: &crate::build::Line| g.routes[l.gtfs_route as usize].route_type;
    for l in m.lines.iter().filter(|l| {
        matches!(l.mode, Mode::Rer | Mode::Transilien | Mode::Ter) || route_type(l) == 2
    }) {
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} |",
            l.short_name,
            l.long_name,
            l.mode.label(),
            l.agency,
            l.line_id
        );
    }
    let ter = m.lines.iter().filter(|l| l.mode == Mode::Ter).count();
    let _ = writeln!(
        s,
        "\nTER présents dans le GTFS : {}.",
        if ter > 0 {
            format!("oui ({ter} lignes)")
        } else {
            "non, à compléter depuis le GTFS SNCF".into()
        }
    );

    let hors: Vec<_> = m.stations.iter().filter(|st| !st.navigo).collect();
    let _ = writeln!(s, "\n## Gares hors forfait Navigo ({})\n", hors.len());
    for st in &hors {
        let _ = writeln!(s, "- {} ({:.4}, {:.4})", st.name, st.lat, st.lon);
    }

    let _ = writeln!(s, "\n## Gares\n");
    let _ = writeln!(s, "{} gares après regroupement.", m.stations.len());

    let mut repl: Vec<_> = m
        .lines
        .iter()
        .filter(|l| l.replacement)
        .map(|l| l.short_name.as_str())
        .collect();
    repl.sort_unstable();
    let _ = writeln!(
        s,
        "\n## Bus de remplacement ({})\n\n{}",
        repl.len(),
        repl.join(", ")
    );
    s
}
