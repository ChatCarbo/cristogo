//! Cœur de calcul d'itinéraires de CristoGo : format du paquet horaires et,
//! à l'étape 2, l'algorithme RAPTOR. Cette crate ne fait aucune entrée/sortie.

pub mod format;

pub use format::{Mode, Timetable, TimetableData};
