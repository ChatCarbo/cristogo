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

/// Nom d'une ligne de RER ou de Transilien (sert à repérer les bus de remplacement).
pub fn is_rail_name(short_name: &str) -> bool {
    let n = short_name.trim().to_uppercase();
    RER.contains(&n.as_str()) || TRANSILIEN.contains(&n.as_str())
}

/// Gares hors forfait Navigo que le GTFS dote pourtant d'une zone tarifaire :
/// branche Château-Thierry de la ligne P, au-delà de Nanteuil-Saâcy (Aisne).
const FORCED_OUT_OF_NAVIGO: [&str; 3] = [
    "Château-Thierry",
    "Nogent-l'Artaud - Charly",
    "Chézy-sur-Marne",
];

pub fn is_forced_out_of_navigo(station_name: &str) -> bool {
    let key = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .map(|c| match c {
                'é' | 'è' | 'ê' => 'e',
                'â' | 'à' => 'a',
                c => c,
            })
            .collect()
    };
    let k = key(station_name);
    FORCED_OUT_OF_NAVIGO.iter().any(|n| key(n) == k)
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
    fn hors_navigo_force() {
        assert!(is_forced_out_of_navigo("Château-Thierry"));
        assert!(is_forced_out_of_navigo("Chateau Thierry"));
        assert!(is_forced_out_of_navigo("Nogent-l’Artaud - Charly"));
        assert!(!is_forced_out_of_navigo("Nanteuil - Saâcy"));
    }

    #[test]
    fn bus_de_remplacement() {
        assert!(is_rail_name("A"));
        assert!(is_rail_name("p"));
        assert!(!is_rail_name("38"));
        assert!(!is_rail_name("N01"));
    }
}
