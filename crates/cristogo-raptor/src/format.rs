//! Format binaire du paquet horaires (`timetable-*.bin`).
//!
//! Le fichier est conçu pour être mappé en mémoire puis lu sans copie : toutes
//! les sections sont des tableaux de `u32` ou `u16` en petit-boutiste, alignés
//! sur 4 octets, dans un ordre fixe. Leurs longueurs se déduisent de l'en-tête.
//!
//! Organisation (une « route » au sens RAPTOR est un motif d'arrêts : toutes les
//! courses d'une même ligne qui desservent exactement la même suite d'arrêts et
//! ne se dépassent pas) :
//!
//! | Section            | Type                 | Longueur              |
//! |--------------------|----------------------|-----------------------|
//! | stop_station       | u32                  | n_stops               |
//! | stop_routes_idx    | u32                  | n_stops + 1           |
//! | stop_routes        | [`StopRoute`]        | n_stop_routes         |
//! | transfers_idx      | u32                  | n_stops + 1           |
//! | transfers          | [`Transfer`]         | n_transfers           |
//! | route_stops_idx    | u32                  | n_routes + 1          |
//! | route_stops        | u32                  | n_route_stops         |
//! | route_trips_idx    | u32                  | n_routes + 1          |
//! | route_line         | u32                  | n_routes              |
//! | route_times_idx    | u32                  | n_routes + 1          |
//! | trip_calendar      | u32                  | n_trips               |
//! | calendars          | u32 (bits = jours)   | n_calendars           |
//! | line_mode          | u32                  | n_lines               |
//! | arrivals           | u16 (minutes)        | n_times (+ bourrage)  |
//! | departures         | u16 (minutes)        | n_times (+ bourrage)  |
//!
//! Les horaires de la course `k` (0 = première de la route) à la position `p`
//! de la route `r` sont à `route_times_idx[r] + k * nb_arrêts(r) + p`.
//! Les heures sont en minutes depuis minuit du jour de service et peuvent
//! dépasser 1440 (courses après minuit, comme dans le GTFS).

use bytemuck::{Pod, Zeroable};

pub const MAGIC: [u8; 4] = *b"CGTT";
pub const VERSION: u32 = 1;
/// Nombre maximal de jours de service représentables (bits d'un `u32`).
pub const MAX_DAYS: u32 = 32;

/// Modes de transport, identiques à la colonne `lines.mode` de `network.sqlite`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mode {
    Metro = 0,
    Rer = 1,
    Transilien = 2,
    Tram = 3,
    Bus = 4,
    Cable = 5,
    Ter = 6,
}

impl Mode {
    pub const ALL: [Mode; 7] = [
        Mode::Metro,
        Mode::Rer,
        Mode::Transilien,
        Mode::Tram,
        Mode::Bus,
        Mode::Cable,
        Mode::Ter,
    ];

    pub fn from_u32(v: u32) -> Option<Mode> {
        Mode::ALL.get(v as usize).copied()
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Metro => "Métro",
            Mode::Rer => "RER",
            Mode::Transilien => "Transilien",
            Mode::Tram => "Tramway",
            Mode::Bus => "Bus",
            Mode::Cable => "Câble",
            Mode::Ter => "TER",
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
pub struct Header {
    pub magic: [u8; 4],
    pub version: u32,
    /// Premier jour de service, en jours depuis le 1er janvier 1970.
    pub start_day: u32,
    pub num_days: u32,
    pub n_stops: u32,
    pub n_routes: u32,
    pub n_trips: u32,
    pub n_times: u32,
    pub n_route_stops: u32,
    pub n_stop_routes: u32,
    pub n_transfers: u32,
    pub n_calendars: u32,
    pub n_lines: u32,
    pub reserved: [u32; 3],
}

/// Une route qui dessert un arrêt, et la position de l'arrêt dans cette route.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
pub struct StopRoute {
    pub route: u32,
    pub pos: u32,
}

/// Correspondance à pied vers un autre arrêt.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
pub struct Transfer {
    pub to: u32,
    pub minutes: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("fichier trop court ou tronqué")]
    Truncated,
    #[error("ce n'est pas un paquet horaires CristoGo")]
    BadMagic,
    #[error("version de format {0} non prise en charge (attendu {VERSION})")]
    BadVersion(u32),
    #[error("données mal alignées en mémoire")]
    Misaligned,
    #[error("index incohérent : {0}")]
    Inconsistent(&'static str),
}

/// Vue sans copie sur un paquet horaires.
#[derive(Debug, Clone, Copy)]
pub struct Timetable<'a> {
    pub header: Header,
    pub stop_station: &'a [u32],
    pub stop_routes_idx: &'a [u32],
    pub stop_routes: &'a [StopRoute],
    pub transfers_idx: &'a [u32],
    pub transfers: &'a [Transfer],
    pub route_stops_idx: &'a [u32],
    pub route_stops: &'a [u32],
    pub route_trips_idx: &'a [u32],
    pub route_line: &'a [u32],
    pub route_times_idx: &'a [u32],
    pub trip_calendar: &'a [u32],
    pub calendars: &'a [u32],
    pub line_mode: &'a [u32],
    pub arrivals: &'a [u16],
    pub departures: &'a [u16],
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn take<T: Pod>(&mut self, n: usize) -> Result<&'a [T], FormatError> {
        let bytes = n * size_of::<T>();
        let padded = bytes.next_multiple_of(4);
        let end = self.pos.checked_add(padded).ok_or(FormatError::Truncated)?;
        if end > self.buf.len() {
            return Err(FormatError::Truncated);
        }
        let slice = &self.buf[self.pos..self.pos + bytes];
        self.pos = end;
        bytemuck::try_cast_slice(slice).map_err(|_| FormatError::Misaligned)
    }
}

impl<'a> Timetable<'a> {
    /// Lit un paquet horaires. `buf` doit être aligné sur 4 octets, ce qui est
    /// toujours le cas d'un fichier mappé en mémoire.
    pub fn from_bytes(buf: &'a [u8]) -> Result<Self, FormatError> {
        let hsize = size_of::<Header>();
        if buf.len() < hsize {
            return Err(FormatError::Truncated);
        }
        let header: Header = bytemuck::pod_read_unaligned(&buf[..hsize]);
        if header.magic != MAGIC {
            return Err(FormatError::BadMagic);
        }
        if header.version != VERSION {
            return Err(FormatError::BadVersion(header.version));
        }
        let h = header;
        let (s, r) = (h.n_stops as usize, h.n_routes as usize);
        let mut c = Cursor { buf, pos: hsize };
        let tt = Timetable {
            header,
            stop_station: c.take(s)?,
            stop_routes_idx: c.take(s + 1)?,
            stop_routes: c.take(h.n_stop_routes as usize)?,
            transfers_idx: c.take(s + 1)?,
            transfers: c.take(h.n_transfers as usize)?,
            route_stops_idx: c.take(r + 1)?,
            route_stops: c.take(h.n_route_stops as usize)?,
            route_trips_idx: c.take(r + 1)?,
            route_line: c.take(r)?,
            route_times_idx: c.take(r + 1)?,
            trip_calendar: c.take(h.n_trips as usize)?,
            calendars: c.take(h.n_calendars as usize)?,
            line_mode: c.take(h.n_lines as usize)?,
            arrivals: c.take(h.n_times as usize)?,
            departures: c.take(h.n_times as usize)?,
        };
        tt.validate()?;
        Ok(tt)
    }

    fn validate(&self) -> Result<(), FormatError> {
        use FormatError::Inconsistent as E;
        let last = |v: &[u32]| v.last().copied().unwrap_or(0) as usize;
        if last(self.stop_routes_idx) != self.stop_routes.len() {
            return Err(E("stop_routes_idx"));
        }
        if last(self.transfers_idx) != self.transfers.len() {
            return Err(E("transfers_idx"));
        }
        if last(self.route_stops_idx) != self.route_stops.len() {
            return Err(E("route_stops_idx"));
        }
        if last(self.route_trips_idx) != self.trip_calendar.len() {
            return Err(E("route_trips_idx"));
        }
        if last(self.route_times_idx) != self.arrivals.len() {
            return Err(E("route_times_idx"));
        }
        Ok(())
    }

    /// Vérification complète des indices (parcourt tout le fichier). La lecture
    /// ne fait que des contrôles de taille, en temps constant ; un indice faux
    /// provoquerait au pire une panique, jamais une lecture hors du fichier.
    /// Le constructeur de paquets appelle cette vérification avant publication.
    pub fn validate_indices(&self) -> Result<(), FormatError> {
        use FormatError::Inconsistent as E;
        let n_stops = self.header.n_stops;
        if self.route_stops.iter().any(|&s| s >= n_stops) {
            return Err(E("route_stops hors bornes"));
        }
        if self.transfers.iter().any(|t| t.to >= n_stops) {
            return Err(E("transfers hors bornes"));
        }
        if self.route_line.iter().any(|&l| l >= self.header.n_lines) {
            return Err(E("route_line hors bornes"));
        }
        if self
            .trip_calendar
            .iter()
            .any(|&c| c >= self.header.n_calendars)
        {
            return Err(E("trip_calendar hors bornes"));
        }
        for r in 0..self.header.n_routes as usize {
            let n_st = (self.route_stops_idx[r + 1] - self.route_stops_idx[r]) as usize;
            let n_tr = (self.route_trips_idx[r + 1] - self.route_trips_idx[r]) as usize;
            let n_ti = (self.route_times_idx[r + 1] - self.route_times_idx[r]) as usize;
            if n_st * n_tr != n_ti {
                return Err(E("taille des horaires d'une route"));
            }
        }
        Ok(())
    }

    pub fn n_stops(&self) -> usize {
        self.header.n_stops as usize
    }

    pub fn n_routes(&self) -> usize {
        self.header.n_routes as usize
    }

    pub fn route_stops(&self, r: usize) -> &'a [u32] {
        &self.route_stops[self.route_stops_idx[r] as usize..self.route_stops_idx[r + 1] as usize]
    }

    pub fn route_n_trips(&self, r: usize) -> usize {
        (self.route_trips_idx[r + 1] - self.route_trips_idx[r]) as usize
    }

    pub fn routes_at(&self, stop: usize) -> &'a [StopRoute] {
        &self.stop_routes
            [self.stop_routes_idx[stop] as usize..self.stop_routes_idx[stop + 1] as usize]
    }

    pub fn transfers_from(&self, stop: usize) -> &'a [Transfer] {
        &self.transfers[self.transfers_idx[stop] as usize..self.transfers_idx[stop + 1] as usize]
    }

    /// Indice global (dans `arrivals`/`departures`) de la course `k` de la route `r` à la position `p`.
    #[inline]
    pub fn time_index(&self, r: usize, k: usize, p: usize) -> usize {
        let n = (self.route_stops_idx[r + 1] - self.route_stops_idx[r]) as usize;
        self.route_times_idx[r] as usize + k * n + p
    }

    /// La course `k` de la route `r` circule-t-elle le jour de service `day` (0 = `start_day`) ?
    #[inline]
    pub fn trip_runs(&self, r: usize, k: usize, day: u32) -> bool {
        let t = self.route_trips_idx[r] as usize + k;
        day < MAX_DAYS && self.calendars[self.trip_calendar[t] as usize] & (1 << day) != 0
    }

    pub fn route_mode(&self, r: usize) -> Option<Mode> {
        Mode::from_u32(self.line_mode[self.route_line[r] as usize])
    }
}

/// Contenu d'un paquet horaires en mémoire, prêt à être sérialisé.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TimetableData {
    pub start_day: u32,
    pub num_days: u32,
    pub stop_station: Vec<u32>,
    pub stop_routes_idx: Vec<u32>,
    pub stop_routes: Vec<StopRoute>,
    pub transfers_idx: Vec<u32>,
    pub transfers: Vec<Transfer>,
    pub route_stops_idx: Vec<u32>,
    pub route_stops: Vec<u32>,
    pub route_trips_idx: Vec<u32>,
    pub route_line: Vec<u32>,
    pub route_times_idx: Vec<u32>,
    pub trip_calendar: Vec<u32>,
    pub calendars: Vec<u32>,
    pub line_mode: Vec<u32>,
    pub arrivals: Vec<u16>,
    pub departures: Vec<u16>,
}

impl TimetableData {
    pub fn to_bytes(&self) -> Vec<u8> {
        let header = Header {
            magic: MAGIC,
            version: VERSION,
            start_day: self.start_day,
            num_days: self.num_days,
            n_stops: self.stop_station.len() as u32,
            n_routes: self.route_line.len() as u32,
            n_trips: self.trip_calendar.len() as u32,
            n_times: self.arrivals.len() as u32,
            n_route_stops: self.route_stops.len() as u32,
            n_stop_routes: self.stop_routes.len() as u32,
            n_transfers: self.transfers.len() as u32,
            n_calendars: self.calendars.len() as u32,
            n_lines: self.line_mode.len() as u32,
            reserved: [0; 3],
        };
        let mut out = Vec::new();
        out.extend_from_slice(bytemuck::bytes_of(&header));
        fn put<T: Pod>(out: &mut Vec<u8>, v: &[T]) {
            out.extend_from_slice(bytemuck::cast_slice(v));
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
        }
        put(&mut out, &self.stop_station);
        put(&mut out, &self.stop_routes_idx);
        put(&mut out, &self.stop_routes);
        put(&mut out, &self.transfers_idx);
        put(&mut out, &self.transfers);
        put(&mut out, &self.route_stops_idx);
        put(&mut out, &self.route_stops);
        put(&mut out, &self.route_trips_idx);
        put(&mut out, &self.route_line);
        put(&mut out, &self.route_times_idx);
        put(&mut out, &self.trip_calendar);
        put(&mut out, &self.calendars);
        put(&mut out, &self.line_mode);
        put(&mut out, &self.arrivals);
        put(&mut out, &self.departures);
        out
    }
}

/// Tampon d'octets aligné sur 4, pour relire un paquet depuis un `Vec` (tests, PC).
pub struct AlignedBytes(Vec<u32>, usize);

impl AlignedBytes {
    pub fn new(bytes: &[u8]) -> Self {
        let mut words = vec![0u32; bytes.len().div_ceil(4)];
        bytemuck::cast_slice_mut::<u32, u8>(&mut words)[..bytes.len()].copy_from_slice(bytes);
        AlignedBytes(words, bytes.len())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &bytemuck::cast_slice(&self.0)[..self.1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> TimetableData {
        // 3 arrêts, 1 route A->B->C avec 2 courses, 1 correspondance B->A.
        TimetableData {
            start_day: 20_000,
            num_days: 14,
            stop_station: vec![0, 1, 2],
            stop_routes_idx: vec![0, 1, 2, 3],
            stop_routes: vec![
                StopRoute { route: 0, pos: 0 },
                StopRoute { route: 0, pos: 1 },
                StopRoute { route: 0, pos: 2 },
            ],
            transfers_idx: vec![0, 0, 1, 1],
            transfers: vec![Transfer { to: 0, minutes: 3 }],
            route_stops_idx: vec![0, 3],
            route_stops: vec![0, 1, 2],
            route_trips_idx: vec![0, 2],
            route_line: vec![0],
            route_times_idx: vec![0, 6],
            trip_calendar: vec![0, 0],
            calendars: vec![0b11],
            line_mode: vec![Mode::Metro as u32],
            arrivals: vec![480, 483, 487, 490, 493, 497],
            departures: vec![480, 484, 487, 490, 494, 497],
        }
    }

    #[test]
    fn aller_retour() {
        let data = sample();
        let bytes = AlignedBytes::new(&data.to_bytes());
        let tt = Timetable::from_bytes(bytes.as_bytes()).unwrap();
        assert_eq!(tt.n_stops(), 3);
        assert_eq!(tt.route_stops(0), &[0, 1, 2]);
        assert_eq!(tt.departures[tt.time_index(0, 1, 1)], 494);
        assert!(tt.trip_runs(0, 0, 1));
        assert!(!tt.trip_runs(0, 0, 2));
        assert_eq!(tt.transfers_from(1), &[Transfer { to: 0, minutes: 3 }]);
        assert_eq!(tt.route_mode(0), Some(Mode::Metro));
    }

    #[test]
    fn refuse_un_fichier_tronque() {
        let bytes = sample().to_bytes();
        let short = AlignedBytes::new(&bytes[..bytes.len() - 8]);
        assert!(matches!(
            Timetable::from_bytes(short.as_bytes()),
            Err(FormatError::Truncated)
        ));
    }

    #[test]
    fn refuse_un_mauvais_magique() {
        let mut bytes = sample().to_bytes();
        bytes[0] = b'X';
        let b = AlignedBytes::new(&bytes);
        assert!(matches!(
            Timetable::from_bytes(b.as_bytes()),
            Err(FormatError::BadMagic)
        ));
    }
}
