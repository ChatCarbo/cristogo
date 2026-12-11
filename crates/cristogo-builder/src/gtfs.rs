//! Lecture d'un jeu GTFS (archive zip ou dossier décompressé).
//!
//! Seules les colonnes utiles sont gardées, et les identifiants texte sont
//! remplacés par des indices denses dès la lecture pour tenir les ~11 millions
//! d'horaires du GTFS IDFM en mémoire raisonnable.

use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

pub enum Source {
    Dir(PathBuf),
    Zip(zip::ZipArchive<BufReader<File>>),
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        if path.is_dir() {
            Ok(Source::Dir(path.to_path_buf()))
        } else {
            let f = File::open(path).with_context(|| format!("ouverture de {}", path.display()))?;
            Ok(Source::Zip(zip::ZipArchive::new(BufReader::new(f))?))
        }
    }

    /// Ouvre un fichier du jeu, ou `None` s'il est absent (fichiers optionnels).
    fn reader(&mut self, name: &str) -> Result<Option<Box<dyn Read + '_>>> {
        match self {
            Source::Dir(dir) => {
                let p = dir.join(name);
                if !p.exists() {
                    return Ok(None);
                }
                Ok(Some(Box::new(BufReader::new(File::open(p)?))))
            }
            Source::Zip(z) => {
                // Certains jeux rangent les fichiers dans un sous-dossier.
                let idx = (0..z.len()).find(|&i| {
                    z.name_for_index(i)
                        .and_then(|n| n.ok())
                        .is_some_and(|n| n == name || n.ends_with(&format!("/{name}")))
                });
                match idx {
                    None => Ok(None),
                    Some(i) => Ok(Some(Box::new(z.by_index(i)?))),
                }
            }
        }
    }

    fn csv(&mut self, name: &str) -> Result<Option<Table<'_>>> {
        let Some(r) = self.reader(name)? else {
            return Ok(None);
        };
        let mut rdr = csv::ReaderBuilder::new()
            .flexible(true)
            .trim(csv::Trim::All)
            .from_reader(r);
        let headers = rdr.byte_headers()?.clone();
        let cols = headers
            .iter()
            .enumerate()
            // Retire un éventuel BOM UTF-8 en tête de fichier.
            .map(|(i, h)| {
                (
                    String::from_utf8_lossy(h)
                        .trim_start_matches('\u{feff}')
                        .to_string(),
                    i,
                )
            })
            .collect();
        Ok(Some(Table {
            name: name.to_string(),
            rdr,
            cols,
        }))
    }

    fn required(&mut self, name: &str) -> Result<Table<'_>> {
        self.csv(name)?
            .with_context(|| format!("fichier GTFS obligatoire absent : {name}"))
    }
}

struct Table<'a> {
    name: String,
    rdr: csv::Reader<Box<dyn Read + 'a>>,
    cols: HashMap<String, usize>,
}

impl Table<'_> {
    fn col(&self, c: &str) -> Result<usize> {
        self.cols
            .get(c)
            .copied()
            .with_context(|| format!("colonne {c} absente de {}", self.name))
    }
    fn opt(&self, c: &str) -> Option<usize> {
        self.cols.get(c).copied()
    }
    fn for_each(mut self, mut f: impl FnMut(&Row) -> Result<()>) -> Result<()> {
        let mut rec = csv::ByteRecord::new();
        let name = self.name.clone();
        while self
            .rdr
            .read_byte_record(&mut rec)
            .with_context(|| format!("lecture de {name}"))?
        {
            f(&Row(&rec)).with_context(|| {
                format!("{name}, ligne {}", rec.position().map_or(0, |p| p.line()))
            })?;
        }
        Ok(())
    }
}

struct Row<'a>(&'a csv::ByteRecord);

impl Row<'_> {
    fn s(&self, i: usize) -> &str {
        self.0
            .get(i)
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("")
            .trim()
    }
    fn os(&self, i: Option<usize>) -> &str {
        i.map_or("", |i| self.s(i))
    }
}

#[derive(Debug, Clone)]
pub struct Agency {
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Route {
    pub id: String,
    pub agency_id: String,
    pub short_name: String,
    pub long_name: String,
    pub route_type: u32,
    pub color: u32,
    pub text_color: u32,
    pub sort_order: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Stop {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub parent: Option<String>,
    pub zone_id: String,
}

#[derive(Debug, Clone)]
pub struct Trip {
    pub route: u32,
    pub service: u32,
    pub shape: Option<u32>,
}

/// Un passage d'une course à un arrêt. Heures en secondes depuis minuit
/// (`None` si absente du GTFS, à interpoler).
#[derive(Debug, Clone, Copy)]
pub struct StopTime {
    pub trip: u32,
    pub seq: u32,
    pub stop: u32,
    pub arr: Option<u32>,
    pub dep: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
pub struct GtfsTransfer {
    pub from: u32,
    pub to: u32,
    pub seconds: Option<u32>,
}

/// Calendrier d'un service : jours de la semaine et dates d'exception.
#[derive(Debug, Clone, Default)]
pub struct Service {
    pub weekdays: [bool; 7],
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    pub added: Vec<NaiveDate>,
    pub removed: Vec<NaiveDate>,
}

impl Service {
    pub fn runs_on(&self, d: NaiveDate) -> bool {
        use chrono::Datelike;
        if self.removed.contains(&d) {
            return false;
        }
        if self.added.contains(&d) {
            return true;
        }
        match (self.start, self.end) {
            (Some(s), Some(e)) => {
                d >= s && d <= e && self.weekdays[d.weekday().num_days_from_monday() as usize]
            }
            _ => false,
        }
    }
}

#[derive(Debug, Default)]
pub struct Gtfs {
    pub agencies: HashMap<String, Agency>,
    pub routes: Vec<Route>,
    pub stops: Vec<Stop>,
    pub trips: Vec<Trip>,
    pub services: Vec<Service>,
    pub stop_times: Vec<StopTime>,
    pub transfers: Vec<GtfsTransfer>,
    /// Tracés `shapes.txt` (lat, lon) triés, s'ils existent.
    pub shapes: Vec<Vec<(f64, f64)>>,
    pub has_frequencies: bool,
}

pub fn parse_time(s: &str) -> Option<u32> {
    let mut it = s.split(':');
    let h: u32 = it.next()?.trim().parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let sec: u32 = it.next().map_or(Some(0), |x| x.parse().ok())?;
    Some(h * 3600 + m * 60 + sec)
}

fn parse_color(s: &str, default: u32) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(default)
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y%m%d").ok()
}

impl Gtfs {
    pub fn load(path: &Path) -> Result<Gtfs> {
        let mut src = Source::open(path)?;
        let mut g = Gtfs::default();

        if let Some(t) = src.csv("agency.txt")? {
            let id = t.opt("agency_id");
            let name = t.col("agency_name")?;
            t.for_each(|r| {
                g.agencies.insert(
                    r.os(id).to_string(),
                    Agency {
                        name: r.s(name).to_string(),
                    },
                );
                Ok(())
            })?;
        }

        let mut route_ids = HashMap::new();
        {
            let t = src.required("routes.txt")?;
            let (id, ag, sn, ln, ty) = (
                t.col("route_id")?,
                t.opt("agency_id"),
                t.opt("route_short_name"),
                t.opt("route_long_name"),
                t.col("route_type")?,
            );
            let (co, tc, so) = (
                t.opt("route_color"),
                t.opt("route_text_color"),
                t.opt("route_sort_order"),
            );
            t.for_each(|r| {
                route_ids.insert(r.s(id).to_string(), g.routes.len() as u32);
                g.routes.push(Route {
                    id: r.s(id).to_string(),
                    agency_id: r.os(ag).to_string(),
                    short_name: r.os(sn).to_string(),
                    long_name: r.os(ln).to_string(),
                    route_type: r.s(ty).parse().context("route_type")?,
                    color: parse_color(r.os(co), 0x777777),
                    text_color: parse_color(r.os(tc), 0xFFFFFF),
                    sort_order: r.os(so).parse().ok(),
                });
                Ok(())
            })?;
        }

        let mut stop_ids = HashMap::new();
        {
            let t = src.required("stops.txt")?;
            let (id, name, lat, lon) = (
                t.col("stop_id")?,
                t.col("stop_name")?,
                t.col("stop_lat")?,
                t.col("stop_lon")?,
            );
            let (par, zone) = (t.opt("parent_station"), t.opt("zone_id"));
            t.for_each(|r| {
                stop_ids.insert(r.s(id).to_string(), g.stops.len() as u32);
                let parent = r.os(par);
                g.stops.push(Stop {
                    id: r.s(id).to_string(),
                    name: r.s(name).to_string(),
                    lat: r.s(lat).parse().unwrap_or(0.0),
                    lon: r.s(lon).parse().unwrap_or(0.0),
                    parent: (!parent.is_empty()).then(|| parent.to_string()),
                    zone_id: r.os(zone).to_string(),
                });
                Ok(())
            })?;
        }

        let mut service_ids: HashMap<String, u32> = HashMap::new();
        let mut service = |g: &mut Gtfs, sid: &str| -> u32 {
            *service_ids.entry(sid.to_string()).or_insert_with(|| {
                g.services.push(Service::default());
                g.services.len() as u32 - 1
            })
        };
        if let Some(t) = src.csv("calendar.txt")? {
            let id = t.col("service_id")?;
            let days: Vec<usize> = [
                "monday",
                "tuesday",
                "wednesday",
                "thursday",
                "friday",
                "saturday",
                "sunday",
            ]
            .iter()
            .map(|d| t.col(d))
            .collect::<Result<_>>()?;
            let (s, e) = (t.col("start_date")?, t.col("end_date")?);
            t.for_each(|r| {
                let i = service(&mut g, r.s(id)) as usize;
                let sv = &mut g.services[i];
                for (k, &c) in days.iter().enumerate() {
                    sv.weekdays[k] = r.s(c) == "1";
                }
                sv.start = parse_date(r.s(s));
                sv.end = parse_date(r.s(e));
                Ok(())
            })?;
        }
        if let Some(t) = src.csv("calendar_dates.txt")? {
            let (id, d, ex) = (
                t.col("service_id")?,
                t.col("date")?,
                t.col("exception_type")?,
            );
            t.for_each(|r| {
                let i = service(&mut g, r.s(id)) as usize;
                let date = parse_date(r.s(d)).context("date")?;
                match r.s(ex) {
                    "1" => g.services[i].added.push(date),
                    "2" => g.services[i].removed.push(date),
                    _ => {}
                }
                Ok(())
            })?;
        }

        let mut shape_ids: HashMap<String, u32> = HashMap::new();
        if let Some(t) = src.csv("shapes.txt")? {
            let (id, lat, lon, seq) = (
                t.col("shape_id")?,
                t.col("shape_pt_lat")?,
                t.col("shape_pt_lon")?,
                t.col("shape_pt_sequence")?,
            );
            let mut pts: Vec<Vec<(u32, f64, f64)>> = Vec::new();
            t.for_each(|r| {
                let i = *shape_ids.entry(r.s(id).to_string()).or_insert_with(|| {
                    pts.push(Vec::new());
                    pts.len() as u32 - 1
                });
                pts[i as usize].push((
                    r.s(seq).parse().unwrap_or(0),
                    r.s(lat).parse().unwrap_or(0.0),
                    r.s(lon).parse().unwrap_or(0.0),
                ));
                Ok(())
            })?;
            g.shapes = pts
                .into_iter()
                .map(|mut v| {
                    v.sort_by_key(|p| p.0);
                    v.into_iter().map(|p| (p.1, p.2)).collect()
                })
                .collect();
        }

        let mut trip_ids = HashMap::new();
        {
            let t = src.required("trips.txt")?;
            let (rid, sid, tid, shp) = (
                t.col("route_id")?,
                t.col("service_id")?,
                t.col("trip_id")?,
                t.opt("shape_id"),
            );
            t.for_each(|r| {
                let Some(&route) = route_ids.get(r.s(rid)) else {
                    bail!("route_id inconnu : {}", r.s(rid))
                };
                let svc = service(&mut g, r.s(sid));
                trip_ids.insert(r.s(tid).to_string(), g.trips.len() as u32);
                g.trips.push(Trip {
                    route,
                    service: svc,
                    shape: shape_ids.get(r.os(shp)).copied(),
                });
                Ok(())
            })?;
        }

        {
            let t = src.required("stop_times.txt")?;
            let (tid, arr, dep, sid, seq) = (
                t.col("trip_id")?,
                t.col("arrival_time")?,
                t.col("departure_time")?,
                t.col("stop_id")?,
                t.col("stop_sequence")?,
            );
            t.for_each(|r| {
                let Some(&trip) = trip_ids.get(r.s(tid)) else {
                    return Ok(());
                };
                let Some(&stop) = stop_ids.get(r.s(sid)) else {
                    bail!("stop_id inconnu : {}", r.s(sid))
                };
                g.stop_times.push(StopTime {
                    trip,
                    seq: r.s(seq).parse().context("stop_sequence")?,
                    stop,
                    arr: parse_time(r.s(arr)),
                    dep: parse_time(r.s(dep)),
                });
                Ok(())
            })?;
        }

        if let Some(t) = src.csv("transfers.txt")? {
            let (f, to, mt) = (
                t.col("from_stop_id")?,
                t.col("to_stop_id")?,
                t.opt("min_transfer_time"),
            );
            let ty = t.opt("transfer_type");
            t.for_each(|r| {
                // transfer_type 3 = correspondance impossible.
                if r.os(ty) == "3" {
                    return Ok(());
                }
                if let (Some(&a), Some(&b)) = (stop_ids.get(r.s(f)), stop_ids.get(r.s(to))) {
                    g.transfers.push(GtfsTransfer {
                        from: a,
                        to: b,
                        seconds: r.os(mt).parse().ok(),
                    });
                }
                Ok(())
            })?;
        }

        g.has_frequencies = src.csv("frequencies.txt")?.is_some();
        Ok(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heures_gtfs() {
        assert_eq!(parse_time("08:05:30"), Some(8 * 3600 + 5 * 60 + 30));
        assert_eq!(parse_time("25:00:00"), Some(25 * 3600));
        assert_eq!(parse_time(" 7:05:00"), Some(7 * 3600 + 300));
        assert_eq!(parse_time(""), None);
    }
}
