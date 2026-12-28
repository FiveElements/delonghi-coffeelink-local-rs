//! Les réglages de la machine elle-même : `0x95` les lit, `0x90` en écrit un, pour de bon.
//!
//! Écrire à une adresse inconnue, c'est changer on ne sait quoi sur un appareil réel : seules celles de
//! [`REGLAGES`] s'écrivent, et seulement si le modèle déclare le réglage. Un [`Ordre`] ne s'obtient
//! donc que par [`preparer`].

use crate::ecam::{Generation, TrameInvalide, sceller, trame_entiere};

/// Lit des réglages, par adresses consécutives. Sans effet de bord.
pub const LECTURE: u8 = 0x95;
/// Écrit un réglage. Persistant.
const ECRITURE: u8 = 0x90;

/// Un bit d'un réglage.
#[derive(Debug, PartialEq, Eq)]
pub struct Interrupteur {
    pub cle: &'static str,
    pub nom: &'static str,
    pub bit: u8,
    /// Le bit à 1 éteint la fonction.
    pub inverse: bool,
    pub drapeau: &'static str,
}

impl Interrupteur {
    pub fn est_actif(&self, octet: u32) -> bool {
        (octet & self.masque() != 0) != self.inverse
    }

    fn masque(&self) -> u32 {
        1 << self.bit
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reglage {
    pub adresse: u16,
    pub cle: &'static str,
    pub nom: &'static str,
    /// Ce que le modèle déclare quand il a ce réglage. `None` : ce sont ses interrupteurs qui le disent.
    pub drapeau: Option<&'static str>,
    pub min: u8,
    pub max: u8,
    /// La propriété qui porte la même valeur, en génération classique puis Striker.
    proprietes: Option<[&'static str; 2]>,
    pub bits: &'static [Interrupteur],
}

impl Reglage {
    pub fn propriete(&self, generation: Generation) -> Option<&'static str> {
        self.proprietes.map(|[classique, striker]| match generation {
            Generation::Classic => classique,
            Generation::Striker => striker,
        })
    }
}

const fn interrupteur(
    cle: &'static str,
    nom: &'static str,
    bit: u8,
    inverse: bool,
    drapeau: &'static str,
) -> Interrupteur {
    Interrupteur { cle, nom, bit, inverse, drapeau }
}

pub const REGLAGES: [Reglage; 6] = [
    Reglage {
        adresse: 50,
        cle: "waterHardness",
        nom: "Dureté de l'eau",
        drapeau: Some("water_hardness_settings"),
        min: 1,
        max: 4,
        proprietes: Some(["d283_mchn_sett_water", "d283_mach_sett_water_hard"]),
        bits: &[],
    },
    Reglage {
        adresse: 61,
        cle: "temperature",
        nom: "Température du café",
        drapeau: Some("globalTemperature"),
        min: 0,
        max: 3,
        proprietes: Some(["d281_mchn_sett_temp", "d281_mach_sett_temperature"]),
        bits: &[],
    },
    Reglage {
        adresse: 62,
        cle: "autoOff",
        nom: "Arrêt automatique",
        drapeau: Some("auto_off_settings"),
        min: 0,
        max: 255,
        proprietes: Some(["d282_mchn_sett_aoff", "d282_mach_sett_auto_off"]),
        bits: &[],
    },
    Reglage {
        adresse: 63,
        cle: "userConf",
        nom: "Options",
        drapeau: None,
        min: 0,
        max: 255,
        proprietes: Some(["d284_mchn_sett_user_conf", "d284_mach_sett_user_conf"]),
        bits: &[
            interrupteur("autoStart", "Démarrage automatique", 0, true, "auto_start_settings"),
            interrupteur("buzzer", "Signal sonore", 2, false, "buzzer_settings"),
            interrupteur("cupLight", "Éclairage de la tasse", 3, false, "cup_light_settings"),
            interrupteur("energySaving", "Économie d'énergie", 4, false, "energy_saving_settings"),
            interrupteur("cupWarmer", "Chauffe-tasses", 5, false, "cup_warmer_settings"),
        ],
    },
    Reglage {
        adresse: 64,
        cle: "autoStartHour",
        nom: "Démarrage automatique, heure",
        drapeau: Some("time_settings"),
        min: 0,
        max: 23,
        proprietes: None,
        bits: &[],
    },
    Reglage {
        adresse: 65,
        cle: "autoStartMinute",
        nom: "Démarrage automatique, minute",
        drapeau: Some("time_settings"),
        min: 0,
        max: 59,
        proprietes: None,
        bits: &[],
    },
];

pub fn reglage(adresse: u16) -> Option<&'static Reglage> {
    REGLAGES.iter().find(|r| r.adresse == adresse)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    #[error("réglage « {0} » inconnu")]
    Inconnu(String),
    #[error("réglage « {0} » non supporté par ce modèle")]
    NonDeclare(&'static str),
    #[error("valeur hors bornes ({min}–{max})")]
    HorsBornes { min: u8, max: u8 },
    #[error("« {0} » attend `{1}`")]
    Forme(&'static str, &'static str),
    /// L'octet porte aussi les autres interrupteurs : le deviner les changerait.
    #[error("« {0} » : lire d'abord les réglages, car les autres options sont écrites en même temps")]
    NonLu(&'static str),
}

/// Une écriture contrôlée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ordre {
    adresse: u16,
    valeur: u8,
    libelle: String,
}

impl Ordre {
    pub fn adresse(&self) -> u16 {
        self.adresse
    }

    pub fn valeur(&self) -> u8 {
        self.valeur
    }

    pub fn libelle(&self) -> &str {
        &self.libelle
    }

    pub fn trame(&self) -> [u8; 12] {
        ecriture(self.adresse, self.valeur.into())
    }
}

/// Contrôle une demande : une `valeur` pour un réglage, `actif` pour un interrupteur.
///
/// `declare` dit si le modèle a ce drapeau ; `lue` rend la valeur d'une adresse, si elle est sûre.
///
/// # Errors
///
/// Tout ce qui n'est pas exactement un réglage de ce modèle, dans ses bornes.
pub fn preparer(
    cle: &str,
    valeur: Option<i64>,
    actif: Option<bool>,
    declare: impl Fn(&str) -> bool,
    lue: impl Fn(u16) -> Option<u32>,
) -> Result<Ordre, Refus> {
    for r in &REGLAGES {
        if r.cle == cle {
            // Écrire l'octet entier changerait des options que ce modèle n'a peut-être pas.
            let Some(drapeau) = r.drapeau else { return Err(Refus::Forme(r.nom, "une option à la fois")) };
            if !declare(drapeau) {
                return Err(Refus::NonDeclare(r.nom));
            }
            let valeur = valeur.ok_or(Refus::Forme(r.nom, "value"))?;
            let valeur = u8::try_from(valeur).ok().filter(|v| (r.min..=r.max).contains(v));
            let valeur = valeur.ok_or(Refus::HorsBornes { min: r.min, max: r.max })?;
            return Ok(Ordre { adresse: r.adresse, valeur, libelle: format!("« {} » à {valeur}", r.nom) });
        }
        if let Some(i) = r.bits.iter().find(|i| i.cle == cle) {
            if !declare(i.drapeau) {
                return Err(Refus::NonDeclare(i.nom));
            }
            let actif = actif.ok_or(Refus::Forme(i.nom, "on"))?;
            let octet = lue(r.adresse).and_then(|v| u8::try_from(v).ok()).ok_or(Refus::NonLu(i.nom))?;
            let masque = 1_u8 << i.bit;
            let valeur = if actif == i.inverse { octet & !masque } else { octet | masque };
            let etat = if actif { "activé" } else { "désactivé" };
            return Ok(Ordre { adresse: r.adresse, valeur, libelle: format!("« {} » {etat}", i.nom) });
        }
    }
    Err(Refus::Inconnu(cle.to_owned()))
}

fn famille(adresse: u16) -> u8 {
    if adresse < 1000 { 0x0f } else { 0xf0 }
}

/// Demande `quantite` réglages à partir de `adresse`.
pub fn demande(adresse: u16, quantite: u8) -> [u8; 9] {
    let [haut, bas] = adresse.to_be_bytes();
    sceller([0x0d, 0x08, LECTURE, famille(adresse), haut, bas, quantite, 0, 0])
}

/// La trame nue, sans contrôle : passer par [`preparer`].
pub fn ecriture(adresse: u16, valeur: u32) -> [u8; 12] {
    let [haut, bas] = adresse.to_be_bytes();
    let [a, b, c, d] = valeur.to_be_bytes();
    sceller([0x0d, 0x0b, ECRITURE, famille(adresse), haut, bas, a, b, c, d, 0, 0])
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReponseInvalide {
    #[error(transparent)]
    Trame(#[from] TrameInvalide),
    #[error("commande inattendue 0x{0:02x}")]
    Commande(u8),
    #[error("aucun réglage")]
    Vide,
}

/// Vrai si cette valeur est une réponse à [`demande`], et non l'écho de la demande elle-même.
pub fn est_reponse(valeur: &str) -> bool {
    crate::decoder_base64(valeur).is_ok_and(|o| o.first() == Some(&0xd0) && o.get(2) == Some(&LECTURE))
}

/// Les couples (adresse, valeur) d'une réponse. Seule la première adresse y est écrite, contrairement
/// aux compteurs : les suivantes s'en déduisent.
pub fn decoder(valeur: &str) -> Result<Vec<(u32, u32)>, ReponseInvalide> {
    let octets = crate::decoder_base64(valeur).map_err(|_| TrameInvalide::Base64)?;
    let trame = trame_entiere(&octets)?;
    if trame[2] != LECTURE {
        return Err(ReponseInvalide::Commande(trame[2]));
    }
    let charge = trame.get(4..trame.len() - 2).unwrap_or_default();
    let Some((&premiere, valeurs)) = charge.split_first_chunk::<2>() else { return Err(ReponseInvalide::Vide) };
    let adresses = u32::from(u16::from_be_bytes(premiere))..;
    let releve: Vec<_> = adresses.zip(valeurs.as_chunks::<4>().0.iter().map(|&v| u32::from_be_bytes(v))).collect();
    if releve.is_empty() { Err(ReponseInvalide::Vide) } else { Ok(releve) }
}
