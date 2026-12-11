//! Classement des lignes GTFS en modes CristoGo, appartenance au paquet de base
//! et repérage des gares hors forfait Navigo.

use crate::gtfs::Route;
use cristogo_raptor::Mode;

const RER: [&str; 5] = ["A", "B", "C", "D", "E"];
const TRANSILIEN: [&str; 9] = ["H", "J", "K", "L", "N", "P", "R", "U", "V"];

/// Mode CristoGo d'une ligne GTFS, ou `None` si le type n'est pas pris en charge.
pub fn mode_of(route: &Route, agency_name: &str) -> Option<Mode> {
    let sn = route.short_name.trim();
    let sn_up = sn.to_uppercase();
    let rer_name = sn_up.strip_prefix("RER ").unwrap_or(&sn_up);
    match route.route_type {
        // Types étendus (100-1700) ramenés aux types de base.
        100..=117 => rail(rer_name, &sn_up, agency_name),
        400..=405 => Some(Mode::Metro),
        700..=716 | 200..=209 | 800 => Some(Mode::Bus),
        900..=906 => Some(Mode::Tram),
        1300..=1307 | 1400 => Some(Mode::Cable),
        0 => Some(Mode::Tram),
        1 => Some(Mode::Metro),
        2 => rail(rer_name, &sn_up, agency_name),
        3 | 11 => Some(Mode::Bus),
        5..=7 => Some(Mode::Cable),
        _ => None,
    }
}

fn rail(rer_name: &str, sn_up: &str, agency_name: &str) -> Option<Mode> {
    if RER.contains(&rer_name) {
        Some(Mode::Rer)
    } else if TRANSILIEN.contains(&rer_name) {
        Some(Mode::Transilien)
    } else if sn_up.starts_with('T')
        && sn_up[1..].chars().all(|c| c.is_ascii_digit())
        && sn_up.len() > 1
    {
        // Tram-trains (T4, T11, T12, T13) parfois typés « Rail ».
        Some(Mode::Tram)
    } else if sn_up.contains("TER") || agency_name.to_uppercase().contains("TER") {
        Some(Mode::Ter)
    } else {
        // Autre route ferrée : on la garde comme Transilien et le rapport la liste.
        Some(Mode::Transilien)
    }
}

/// Contour grossier de Paris intra-muros (portes du boulevard périphérique),
/// en (lat, lon), dans le sens horaire depuis la porte de Saint-Cloud.
/// Sert à choisir les bus du paquet de base : une erreur de quelques
/// centaines de mètres ne change que le paquet d'une poignée de lignes.
const PARIS: [(f64, f64); 16] = [
    (48.8380, 2.2570), // Saint-Cloud
    (48.8480, 2.2580), // Auteuil
    (48.8710, 2.2750), // Dauphine
    (48.8780, 2.2820), // Maillot
    (48.8940, 2.3130), // Clichy
    (48.8980, 2.3300), // Saint-Ouen
    (48.8980, 2.3590), // La Chapelle
    (48.8970, 2.3860), // La Villette
    (48.8880, 2.3920), // Pantin
    (48.8640, 2.4090), // Bagnolet
    (48.8530, 2.4100), // Montreuil
    (48.8470, 2.4100), // Vincennes
    (48.8350, 2.4050), // Dorée
    (48.8190, 2.3600), // Italie
    (48.8230, 2.3250), // Orléans
    (48.8320, 2.2870), // Versailles
];

pub fn in_paris(lat: f64, lon: f64) -> bool {
    point_in_polygon(lat, lon, &PARIS)
}

fn point_in_polygon(lat: f64, lon: f64, poly: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (yi, xi) = poly[i];
        let (yj, xj) = poly[j];
        if (yi > lat) != (yj > lat) && lon < (xj - xi) * (lat - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Une zone tarifaire Navigo (1 à 5) est-elle renseignée ?
pub fn is_navigo_zone(zone_id: &str) -> bool {
    matches!(zone_id.trim(), "1" | "2" | "3" | "4" | "5")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(sn: &str, ty: u32) -> Route {
        Route {
            id: String::new(),
            agency_id: String::new(),
            short_name: sn.into(),
            long_name: String::new(),
            route_type: ty,
            color: 0,
            text_color: 0,
            sort_order: None,
        }
    }

    #[test]
    fn modes() {
        assert_eq!(mode_of(&route("1", 1), ""), Some(Mode::Metro));
        assert_eq!(mode_of(&route("B", 2), ""), Some(Mode::Rer));
        assert_eq!(mode_of(&route("RER B", 2), ""), Some(Mode::Rer));
        assert_eq!(mode_of(&route("P", 2), ""), Some(Mode::Transilien));
        assert_eq!(mode_of(&route("T4", 2), ""), Some(Mode::Tram));
        assert_eq!(mode_of(&route("T3a", 0), ""), Some(Mode::Tram));
        assert_eq!(mode_of(&route("TER", 2), ""), Some(Mode::Ter));
        assert_eq!(mode_of(&route("38", 3), ""), Some(Mode::Bus));
        assert_eq!(mode_of(&route("C1", 6), ""), Some(Mode::Cable));
        assert_eq!(mode_of(&route("X", 4), ""), None);
    }

    #[test]
    fn paris() {
        assert!(in_paris(48.8584, 2.3470)); // Châtelet
        assert!(in_paris(48.8867, 2.3431)); // Montmartre
        assert!(!in_paris(48.8924, 2.2360)); // La Défense
        assert!(!in_paris(48.9362, 2.3574)); // Saint-Denis
        assert!(!in_paris(48.8049, 2.1204)); // Versailles
    }
}
