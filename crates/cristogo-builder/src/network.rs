//! Écriture de `network.sqlite` : lignes, gares, recherche plein texte, tracés.

use crate::build::Model;
use crate::gtfs::Gtfs;
use anyhow::Result;
use rusqlite::{Connection, params};
use std::collections::HashSet;
use std::path::Path;

pub const SCHEMA: &str = r#"
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);

CREATE TABLE lines (
    line_idx INTEGER PRIMARY KEY,     -- index dense, partagé avec les paquets horaires
    line_id TEXT NOT NULL UNIQUE,     -- ex. "IDFM:C01371"
    short_name TEXT NOT NULL,
    long_name TEXT NOT NULL,
    mode INTEGER NOT NULL,            -- 0 métro, 1 RER, 2 Transilien, 3 tram, 4 bus, 5 câble, 6 TER
    color INTEGER NOT NULL,           -- 0xRRGGBB
    text_color INTEGER NOT NULL,
    sort_order INTEGER NOT NULL,
    in_base INTEGER NOT NULL          -- 1 = paquet de base, 0 = paquet des autres bus
);

CREATE TABLE stations (
    station_idx INTEGER PRIMARY KEY,  -- index dense
    stop_id TEXT NOT NULL UNIQUE,     -- zone d'arrêt IDFM
    name TEXT NOT NULL,
    lat REAL NOT NULL,
    lon REAL NOT NULL,
    navigo INTEGER NOT NULL DEFAULT 1, -- 0 = hors forfait Navigo
    in_base INTEGER NOT NULL
);

CREATE VIRTUAL TABLE stations_fts USING fts5(
    name, content='stations', content_rowid='station_idx',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TABLE station_lines (
    station_idx INTEGER NOT NULL,
    line_idx INTEGER NOT NULL,
    PRIMARY KEY (station_idx, line_idx)
) WITHOUT ROWID;

CREATE TABLE line_shapes (            -- une ligne peut avoir plusieurs branches
    line_idx INTEGER NOT NULL,
    seq INTEGER NOT NULL,
    polyline BLOB NOT NULL,           -- Douglas-Peucker puis encodage polyline (précision 1e-5)
    PRIMARY KEY (line_idx, seq)
) WITHOUT ROWID;
"#;

pub fn write(path: &Path, g: &Gtfs, m: &Model, meta: &[(&str, String)]) -> Result<()> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    let mut db = Connection::open(path)?;
    db.execute_batch("PRAGMA journal_mode=OFF; PRAGMA synchronous=OFF; PRAGMA page_size=4096;")?;
    db.execute_batch(SCHEMA)?;
    let tx = db.transaction()?;
    {
        let mut st = tx.prepare("INSERT INTO meta VALUES (?1, ?2)")?;
        for (k, v) in meta {
            st.execute(params![k, v])?;
        }
        let mut st = tx.prepare("INSERT INTO lines VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)")?;
        for (i, l) in m.lines.iter().enumerate() {
            let so = g.routes[l.gtfs_route as usize]
                .sort_order
                .unwrap_or(i as u32);
            st.execute(params![
                i as i64,
                l.line_id,
                l.short_name,
                l.long_name,
                l.mode as u32,
                l.color,
                l.text_color,
                so,
                l.in_base
            ])?;
        }
        let mut st = tx.prepare("INSERT INTO stations VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
        let mut sl = tx.prepare("INSERT INTO station_lines VALUES (?1, ?2)")?;
        for (i, s) in m.stations.iter().enumerate() {
            st.execute(params![
                i as i64, s.stop_id, s.name, s.lat, s.lon, s.navigo, s.in_base
            ])?;
            for &l in &s.lines {
                sl.execute(params![i as i64, l])?;
            }
        }
        let mut st = tx.prepare("INSERT INTO line_shapes VALUES (?1, ?2, ?3)")?;
        for (line, polys) in shapes(g, m).into_iter().enumerate() {
            for (seq, p) in polys.into_iter().enumerate() {
                st.execute(params![line as i64, seq as i64, p])?;
            }
        }
    }
    tx.execute_batch("INSERT INTO stations_fts(stations_fts) VALUES ('rebuild');")?;
    tx.commit()?;
    db.execute_batch("PRAGMA optimize; VACUUM;")?;
    Ok(())
}

/// Tracés encodés de chaque ligne : on garde les motifs qui ajoutent au moins
/// un tronçon (paire d'arrêts consécutifs) pas encore dessiné.
fn shapes(g: &Gtfs, m: &Model) -> Vec<Vec<Vec<u8>>> {
    let mut by_line: Vec<Vec<usize>> = vec![Vec::new(); m.lines.len()];
    for (i, p) in m.patterns.iter().enumerate() {
        by_line[p.line as usize].push(i);
    }
    by_line
        .into_iter()
        .map(|mut pats| {
            pats.sort_by_key(|&i| std::cmp::Reverse(m.patterns[i].stops.len()));
            let mut seen: HashSet<(u32, u32)> = HashSet::new();
            let mut out = Vec::new();
            for i in pats {
                let p = &m.patterns[i];
                let edges: Vec<(u32, u32)> = p
                    .stops
                    .windows(2)
                    .map(|w| (w[0].min(w[1]), w[0].max(w[1])))
                    .collect();
                if edges.iter().all(|e| seen.contains(e)) {
                    continue;
                }
                seen.extend(edges);
                let pts: Vec<(f64, f64)> = match p.shape.and_then(|s| g.shapes.get(s as usize)) {
                    Some(s) if s.len() >= 2 => s.clone(),
                    _ => p
                        .stops
                        .iter()
                        .map(|&s| (g.stops[s as usize].lat, g.stops[s as usize].lon))
                        .collect(),
                };
                out.push(encode_polyline(&simplify(&pts, 0.00012)).into_bytes());
            }
            out
        })
        .collect()
}

/// Simplification de Douglas-Peucker (tolérance en degrés, ~13 m pour 0,00012).
pub fn simplify(pts: &[(f64, f64)], eps: f64) -> Vec<(f64, f64)> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (mut best, mut idx) = (0.0, 0);
        for i in a + 1..b {
            let d = seg_dist(pts[i], pts[a], pts[b]);
            if d > best {
                best = d;
                idx = i;
            }
        }
        if best > eps {
            keep[idx] = true;
            stack.push((a, idx));
            stack.push((idx, b));
        }
    }
    pts.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    let (x, y) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt()
}

/// Encodage « polyline » de Google, précision 1e-5.
pub fn encode_polyline(pts: &[(f64, f64)]) -> String {
    let mut out = String::new();
    let (mut plat, mut plon) = (0i64, 0i64);
    for &(lat, lon) in pts {
        let (la, lo) = ((lat * 1e5).round() as i64, (lon * 1e5).round() as i64);
        enc(la - plat, &mut out);
        enc(lo - plon, &mut out);
        plat = la;
        plon = lo;
    }
    out
}

fn enc(v: i64, out: &mut String) {
    let mut v = if v < 0 { !(v << 1) } else { v << 1 } as u64;
    while v >= 0x20 {
        out.push((((v & 0x1f) | 0x20) as u8 + 63) as char);
        v >>= 5;
    }
    out.push((v as u8 + 63) as char);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polyline_reference_google() {
        // Exemple de la documentation Google.
        let pts = [(38.5, -120.2), (40.7, -120.95), (43.252, -126.453)];
        assert_eq!(encode_polyline(&pts), "_p~iF~ps|U_ulLnnqC_mqNvxq`@");
    }

    #[test]
    fn douglas_peucker() {
        let pts = [(0.0, 0.0), (0.5, 0.00001), (1.0, 0.0), (1.0, 1.0)];
        assert_eq!(
            simplify(&pts, 0.001),
            vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]
        );
    }
}
