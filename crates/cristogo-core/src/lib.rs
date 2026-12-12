//! Cœur de CristoGo, indépendant de l'interface : réseau (SQLite), recherche
//! de gares, gares à proximité et calcul d'itinéraire hors ligne.
//!
//! L'app Android l'utilise à travers `cristogo-ffi` (UniFFI).

mod engine;
mod network;

pub use engine::{
    Departure, Engine, JourneyLeg, JourneyPlan, LegKind, Place, PlanOptions, TripStop,
};
pub use network::{Line, Network, Station};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("base réseau : {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("fichier : {0}")]
    Io(#[from] std::io::Error),
    #[error("paquet horaires : {0}")]
    Format(#[from] cristogo_raptor::format::FormatError),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Distance à vol d'oiseau en mètres.
pub fn distance_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    let r = 6_371_000.0;
    let (la1, la2) = (a.0.to_radians(), b.0.to_radians());
    let dla = la2 - la1;
    let dlo = (b.1 - a.1).to_radians();
    let h = (dla / 2.0).sin().powi(2) + la1.cos() * la2.cos() * (dlo / 2.0).sin().powi(2);
    2.0 * r * h.sqrt().asin()
}

/// Minutes de marche estimées : distance × 1,3 à 4,5 km/h (75 m/min).
pub fn walk_minutes(dist_m: f64, speed_m_per_min: f64) -> u32 {
    ((dist_m * 1.3 / speed_m_per_min).ceil() as u32).max(1)
}
