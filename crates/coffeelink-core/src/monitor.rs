//! Décodage du monitor (`0x75`) : état, capteurs, alarmes et progression.
//!
//! Port de `src/lib/monitor.ts`, où l'origine de chaque octet est documentée.

use serde::Serialize;

use crate::ecam::{self, TrameInvalide};

/// Index de bit → alarme. Un index absent est écarté par l'app officielle sur cette génération.
const ALARMES: [(u8, &str); 18] = [
    (0, "EMPTY_WATER_TANK"),
    (1, "COFFEE_WASTE_CONTAINER_FULL"),
    (2, "DESCALE_ALARM"),
    (3, "REPLACE_WATER_FILTER"),
    (4, "COFFE_GROUND_TOO_FINE"),
    (5, "COFFEE_BEANS_EMPTY"),
    (6, "MACHINE_TO_SERVICE"),
    (8, "TOO_MUCH_COFFEE"),
    (9, "COFFEE_INFUSER_MOTOR_NOT_WORKING"),
    (11, "EMPTY_DRIP_TRAY"),
    (12, "HYDRAULIC_CIRCUIT_PROBLEM"),
    (14, "CLEAN_KNOB"),
    (15, "COFFEE_BEANS_EMPTY_TWO"),
    (17, "BEAN_HOPPER_ABSENT"),
    (18, "GRID_PRESENCE"),
    (19, "INFUSER_SENSE"),
    (22, "EXPANSION_SUBMODULES_PROB"),
    (25, "CONDENSE_FAN_PROBLEM"),
];

/// Position dans le champ de 16 bits (octets 5 et 6), nom du protocole, libellé.
const CAPTEURS: [(u8, &str, &str); 13] = [
    (0, "WATER_SPOUT", "buse à eau"),
    (1, "MOTOR_UP", "moteur haut"),
    (2, "MOTOR_DOWN", "moteur bas"),
    (3, "COFFEE_WASTE_CONTAINER", "bac à marc"),
    (4, "WATER_TANK_ABSENT", "réservoir d'eau absent"),
    (5, "KNOB", "molette"),
    (6, "WATER_LEVEL_LOW", "niveau d'eau bas"),
    (7, "COFFEE_JUG", "verseuse"),
    (8, "IFD_CARAFFE", "carafe à lait (mousse)"),
    (9, "CIOCCO_TANK", "carafe à lait (nettoyage)"),
    (10, "CLEAN_KNOB", "molette nettoyage"),
    (13, "DOOR_OPENED", "porte ouverte"),
    (14, "PREGROUND_DOOR_OPENED", "trappe café moulu ouverte"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Capteur {
    pub name: &'static str,
    pub label: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Alarme {
    pub bit: u8,
    pub name: Option<&'static str>,
    pub ignored: bool,
}

/// Les noms de champs sérialisés sont ceux de l'API de la version Node.js.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub state_byte: u8,
    pub switch_bits: u16,
    pub switches: Vec<Capteur>,
    pub alarm_bits: u32,
    pub alarms: Vec<Alarme>,
    pub fonction: Option<u8>,
    pub etape: Option<u8>,
    /// `None` au repos : la machine republie alors un 0 qui ne veut rien dire.
    pub pourcent: Option<u8>,
    pub etape_cle: Option<&'static str>,
    /// `None` : trame trop courte pour le savoir. À ne jamais lire comme « en préparation ».
    pub au_repos: Option<bool>,
    pub raw: String,
}

/// Le nom d'une étape, ou `None` pour un couple que ni l'app ni les relevés ne nomment.
fn nom_etape(fonction: u8, etape: u8) -> Option<&'static str> {
    Some(match (fonction, etape) {
        (5, 2 | 4 | 6) | (7, 7) | (10, 1) => "chauffe",
        (7, 4) | (10, 2 | 7) => "mouture",
        (7, 8) => "infusion",
        (7, 11) | (16, 2 | 4) => "cafe",
        (7, 13 | 14) => "fini",
        (10, 4) | (17, 1..=3) => "lait",
        (11, 3) => "eauChaude",
        _ => return None,
    })
}

pub fn decoder(valeur: &str) -> Result<Monitor, TrameInvalide> {
    let octets = crate::decoder_base64(valeur).map_err(|_| TrameInvalide::Base64)?;
    let trame = ecam::trame_entiere(&octets)?;
    // Les deux derniers octets sont le CRC : rien ne doit les lire comme une donnée.
    let d = &trame[..trame.len() - 2];
    if d.len() < 9 {
        return Err(TrameInvalide::TropCourte(trame.len()));
    }
    let octet = |i: usize| d.get(i).copied();

    let switch_bits = u16::from_le_bytes([d[5], d[6]]);
    let alarm_bits = u32::from_le_bytes([d[7], d[8], octet(12).unwrap_or(0), octet(13).unwrap_or(0)]);
    let (fonction, etape) = (octet(9), octet(10));
    // L'étape 0 est le repos quelle que soit la fonction (carafe en place), et la fonction 0 aussi
    // quelle que soit l'étape (machine en veille). Deux cas relevés sur la vraie machine.
    let au_repos = etape.map(|e| e == 0 || fonction == Some(0));
    let en_cours = au_repos != Some(true);

    Ok(Monitor {
        state_byte: d[4],
        switch_bits,
        switches: CAPTEURS
            .iter()
            .filter(|(bit, ..)| (switch_bits >> bit) & 1 == 1)
            .map(|&(_, name, label)| Capteur { name, label })
            .collect(),
        alarm_bits,
        alarms: (0..32)
            .filter(|bit| (alarm_bits >> bit) & 1 == 1)
            .map(|bit| {
                let name = ALARMES.iter().find(|(b, _)| *b == bit).map(|&(_, nom)| nom);
                Alarme { bit, name, ignored: name.is_none() }
            })
            .collect(),
        fonction,
        etape,
        pourcent: octet(11).filter(|_| en_cours),
        etape_cle: fonction.zip(etape).filter(|_| en_cours).and_then(|(f, e)| nom_etape(f, e)),
        au_repos,
        raw: ecam::hexa(trame),
    })
}
