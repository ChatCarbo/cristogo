//! Cœur de calcul d'itinéraires de CristoGo : format du paquet horaires et
//! algorithme RAPTOR avec évitements. Cette crate ne fait aucune entrée/sortie.

pub mod format;
pub mod raptor;
#[doc(hidden)]
pub mod synth;

pub use format::{Mode, Timetable, TimetableData};
pub use raptor::{Avoid, Journey, Leg, Query, Raptor};
