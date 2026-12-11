//! Lecture de `network.sqlite` : lignes, gares, recherche plein texte et
//! grille spatiale en mémoire pour les gares à proximité.

use crate::{Result, distance_m};
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub idx: u32,
    pub id: String,
    pub short_name: String,
    pub long_name: String,
    pub mode: u32,
    pub color: u32,
    pub text_color: u32,
    pub replacement: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    pub idx: u32,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub navigo: bool,
    pub lines: Vec<u32>,
}

/// Taille d'une case de la grille : environ 500 m.
const CELL_DEG: f64 = 0.005;

pub struct Network {
    db: Mutex<Connection>,
    lines: Vec<Line>,
    stations: Vec<Station>,
    grid: HashMap<(i32, i32), Vec<u32>>,
}

fn cell(lat: f64, lon: f64) -> (i32, i32) {
    (
        (lat / CELL_DEG).floor() as i32,
        (lon / CELL_DEG).floor() as i32,
    )
}

impl Network {
    pub fn open(path: &Path) -> Result<Network> {
        let db = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let lines = db
            .prepare(
                "SELECT line_idx, line_id, short_name, long_name, mode, color, text_color, replacement
                 FROM lines ORDER BY line_idx",
            )?
            .query_map([], |r| {
                Ok(Line {
                    idx: r.get(0)?,
                    id: r.get(1)?,
                    short_name: r.get(2)?,
                    long_name: r.get(3)?,
                    mode: r.get(4)?,
                    color: r.get(5)?,
                    text_color: r.get(6)?,
                    replacement: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut stations = db
            .prepare(
                "SELECT station_idx, name, lat, lon, navigo FROM stations ORDER BY station_idx",
            )?
            .query_map([], |r| {
                Ok(Station {
                    idx: r.get(0)?,
                    name: r.get(1)?,
                    lat: r.get(2)?,
                    lon: r.get(3)?,
                    navigo: r.get(4)?,
                    lines: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        {
            let mut st = db.prepare(
                "SELECT station_idx, line_idx FROM station_lines ORDER BY station_idx, line_idx",
            )?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let (s, l): (u32, u32) = (r.get(0)?, r.get(1)?);
                if let Some(station) = stations.get_mut(s as usize) {
                    station.lines.push(l);
                }
            }
        }
        let mut grid: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for s in &stations {
            grid.entry(cell(s.lat, s.lon)).or_default().push(s.idx);
        }
        Ok(Network {
            db: Mutex::new(db),
            lines,
            stations,
            grid,
        })
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub fn line(&self, idx: u32) -> Option<&Line> {
        self.lines.get(idx as usize)
    }

    pub fn stations(&self) -> &[Station] {
        &self.stations
    }

    pub fn station(&self, idx: u32) -> Option<&Station> {
        self.stations.get(idx as usize)
    }

    /// Recherche de gares par nom, insensible aux accents et à la casse ;
    /// chaque mot tapé est un préfixe (« gare l » trouve « Gare de Lyon »).
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<Station>> {
        let terms: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|t| !t.is_empty())
            .map(|t| format!("\"{t}\"*"))
            .collect();
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        let fts = terms.join(" ");
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        // Les gares très desservies d'abord, à pertinence égale.
        let ids: Vec<u32> = db
            .prepare_cached(
                "SELECT rowid FROM stations_fts WHERE stations_fts MATCH ?1
                 ORDER BY rank LIMIT ?2",
            )?
            .query_map(params![fts, limit * 4], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut out: Vec<Station> = ids
            .iter()
            .filter_map(|&i| self.station(i).cloned())
            .collect();
        let first = query.trim().to_lowercase();
        out.sort_by_key(|s| {
            (
                !s.name.to_lowercase().starts_with(&first),
                std::cmp::Reverse(s.lines.len()),
            )
        });
        out.truncate(limit as usize);
        Ok(out)
    }

    /// Gares dans un rayon donné, de la plus proche à la plus lointaine.
    pub fn nearby(&self, lat: f64, lon: f64, radius_m: f64, limit: usize) -> Vec<(u32, f64)> {
        let reach = (radius_m / 111_000.0 / CELL_DEG).ceil() as i32 + 1;
        let (cy, cx) = cell(lat, lon);
        let mut out = Vec::new();
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                if let Some(v) = self.grid.get(&(cy + dy, cx + dx)) {
                    for &i in v {
                        let s = &self.stations[i as usize];
                        let d = distance_m((lat, lon), (s.lat, s.lon));
                        if d <= radius_m {
                            out.push((i, d));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
        out.truncate(limit);
        out
    }

    /// Tracés encodés (polyline Google, précision 1e-5) d'une ligne.
    pub fn line_shapes(&self, line_idx: u32) -> Result<Vec<String>> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let v = db
            .prepare_cached("SELECT polyline FROM line_shapes WHERE line_idx = ?1 ORDER BY seq")?
            .query_map([line_idx], |r| r.get::<_, Vec<u8>>(0))?
            .map(|r| r.map(|b| String::from_utf8_lossy(&b).into_owned()))
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn meta(&self, key: &str) -> Option<String> {
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .ok()
    }
}
