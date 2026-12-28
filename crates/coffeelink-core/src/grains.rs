//! Profils de grains (« Bean System ») et leur affinage (« Bean Adapt »).
//!
//! La machine a six entrées : l'index 0 est l'interrupteur de la fonction, les suivantes des cafés.
//! Elle ne connaît d'un café qu'un nom et trois réglages.

use serde::Serialize;

use crate::ecam::{TrameInvalide, hexa, sceller, trame_entiere};

/// Lit un profil. Sans effet de bord.
pub const LECTURE: u8 = 0xba;
/// Choisit le profil actif.
const SELECTION: u8 = 0xb9;
/// Écrit un profil, ou le supprime. Persistant.
const ECRITURE: u8 = 0xbb;

/// Porte le profil actif et ce que la machine a mesuré. Se lit comme une propriété, sans trame.
pub const PROPRIETE_SYNC: &str = "d260_beansystem_sync_par";
const COMMANDE_SYNC: u8 = 0xa1;
const PARAMETRE_SYNC: u16 = 500;

/// Longueur d'un nom, en unités UTF-16 : la machine n'en retient pas plus.
pub const NOM_MAX: usize = 20;

/// Une plage de réglage, bornes comprises.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Bornes {
    pub min: u8,
    pub max: u8,
    /// Faux : plage de prudence, que ni la machine ni De'Longhi ne confirment.
    #[serde(rename = "verified")]
    pub verifiees: bool,
}

pub const MOUTURE: Bornes = Bornes { min: 1, max: 7, verifiees: true };
pub const AROME: Bornes = Bornes { min: 1, max: 5, verifiees: true };
pub const TEMPERATURE: Bornes = Bornes { min: 0, max: 5, verifiees: false };

impl Bornes {
    fn exiger(self, quoi: &'static str, valeur: i64) -> Result<u8, Refus> {
        u8::try_from(valeur).ok().filter(|v| (self.min..=self.max).contains(v)).ok_or(Refus::HorsBornes {
            quoi,
            min: self.min,
            max: self.max,
        })
    }

    /// La valeur ramenée dans la plage.
    fn rogner(self, valeur: i64) -> u8 {
        u8::try_from(valeur.clamp(self.min.into(), self.max.into())).unwrap_or(self.max)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    #[error("{quoi} hors bornes ({min}–{max})")]
    HorsBornes { quoi: &'static str, min: u8, max: u8 },
    #[error("emplacement hors bornes (1–{})", Emplacement::MAX)]
    Emplacement,
    #[error("temps d'écoulement invalide")]
    Ecoulement,
    #[error("{0} invalide : attendu 1, 2 ou 3")]
    Reponse(&'static str),
    #[error("mélange inconnu : attendu 1 (100 % arabica) ou 2 (arabica + robusta)")]
    Melange,
    #[error("torréfaction invalide : attendu un entier de 1 (claire) à 4 (très foncée)")]
    Torrefaction,
}

/// Les trois réglages d'un café, toujours dans leurs bornes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Reglages {
    #[serde(rename = "grinder")]
    mouture: u8,
    temperature: u8,
    #[serde(rename = "aroma")]
    arome: u8,
}

impl Reglages {
    /// Refuse au lieu de rogner : l'encodage tient sur un octet, une valeur fausse partirait.
    pub fn new(mouture: i64, temperature: i64, arome: i64) -> Result<Self, Refus> {
        Ok(Self {
            mouture: MOUTURE.exiger("mouture", mouture)?,
            arome: AROME.exiger("arôme", arome)?,
            temperature: TEMPERATURE.exiger("température", temperature)?,
        })
    }

    pub fn mouture(self) -> u8 {
        self.mouture
    }

    pub fn temperature(self) -> u8 {
        self.temperature
    }

    pub fn arome(self) -> u8 {
        self.arome
    }
}

/// Un emplacement de café. L'index 0, qui n'en est pas un, ne peut être ni choisi ni écrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emplacement(u8);

impl Emplacement {
    pub const MAX: u8 = 5;

    pub fn new(index: i64) -> Result<Self, Refus> {
        u8::try_from(index).ok().filter(|i| (1..=Self::MAX).contains(i)).map(Self).ok_or(Refus::Emplacement)
    }

    pub fn index(self) -> u8 {
        self.0
    }
}

/// Demande un profil. La réponse arrive par la propriété `d25n_beansystem_n`, pas par `data_response`.
pub fn demande(index: u8) -> [u8; 7] {
    sceller([0x0d, 0x06, LECTURE, 0xf0, index, 0, 0])
}

pub fn selection(emplacement: Emplacement) -> [u8; 7] {
    sceller([0x0d, 0x06, SELECTION, 0xf0, emplacement.0, 0, 0])
}

/// Écrit un profil ; `visible` faux le supprime. Le doublement de la mouture des Striker n'est pas
/// fait : ne pas envoyer cette trame à l'une d'elles.
pub fn ecriture(emplacement: Emplacement, nom: &str, r: Reglages, visible: bool) -> [u8; 52] {
    let mut trame = [0; 52];
    trame[..5].copy_from_slice(&[0x0d, 0x33, ECRITURE, 0xf0, emplacement.0]);
    trame[5..45].copy_from_slice(&encoder_nom(nom));
    trame[45..50].copy_from_slice(&[r.mouture, r.temperature, r.arome, 0, u8::from(visible)]);
    sceller(trame)
}

/// Le nom tel que la machine le retiendra : une paire de substitution n'est jamais coupée.
fn unites(nom: &str) -> Vec<u16> {
    let mut unites: Vec<u16> = nom.encode_utf16().take(NOM_MAX).collect();
    if unites.last().is_some_and(|u| (0xd800..0xdc00).contains(u)) {
        unites.pop();
    }
    unites
}

pub fn tronquer_nom(nom: &str) -> String {
    String::from_utf16_lossy(&unites(nom))
}

/// UTF-16 gros-boutien, complété de zéros.
fn encoder_nom(nom: &str) -> [u8; 2 * NOM_MAX] {
    let mut octets = [0; 2 * NOM_MAX];
    for (case, unite) in octets.as_chunks_mut::<2>().0.iter_mut().zip(unites(nom)) {
        *case = unite.to_be_bytes();
    }
    octets
}

fn decoder_nom(octets: &[u8]) -> Option<String> {
    if octets.iter().all(|&o| o == 0) {
        return None;
    }
    let unites: Vec<u16> = octets.as_chunks::<2>().0.iter().map(|&u| u16::from_be_bytes(u)).collect();
    let nom = String::from_utf16_lossy(&unites);
    // Les blancs de JavaScript, à deux caractères près de ceux de Rust.
    let blanc = |c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}');
    Some(nom.trim_end_matches('\0').trim_matches(blanc).to_owned())
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReponseInvalide {
    #[error(transparent)]
    Trame(#[from] TrameInvalide),
    #[error("commande inattendue 0x{0:02x}")]
    Commande(u8),
    #[error("trame trop courte pour un profil")]
    Courte,
    #[error("paramètre {0} au lieu de {PARAMETRE_SYNC}")]
    Parametre(u16),
    #[error("charge utile de {0} octets")]
    Charge(usize),
}

/// Un profil lu. Mêmes champs, dans le même ordre, que la base de la version Node.js.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Profil {
    pub index: u8,
    /// `None` : jamais nommé.
    #[serde(rename = "name")]
    pub nom: Option<String>,
    #[serde(rename = "grinder")]
    pub mouture: u8,
    pub temperature: u8,
    #[serde(rename = "aroma")]
    pub arome: u8,
    /// Faux : supprimé.
    pub visible: bool,
    #[serde(rename = "active")]
    pub actif: bool,
    pub hex: String,
}

pub fn decoder(valeur: &str) -> Result<Profil, ReponseInvalide> {
    let octets = crate::decoder_base64(valeur).map_err(|_| TrameInvalide::Base64)?;
    let trame = trame_entiere(&octets)?;
    if trame[2] != LECTURE {
        return Err(ReponseInvalide::Commande(trame[2]));
    }
    // L'octet 50 doit précéder le CRC, sinon « actif » lirait un octet de CRC.
    let &[mouture, temperature, arome, _, visible, actif] =
        trame[..trame.len() - 2].get(45..51).and_then(|r| r.as_array()).ok_or(ReponseInvalide::Courte)?;
    Ok(Profil {
        index: trame[4],
        nom: decoder_nom(&trame[5..45]),
        mouture,
        temperature,
        arome,
        visible: visible == 1,
        actif: actif != 0,
        hex: hexa(trame),
    })
}

/// Ce que porte [`PROPRIETE_SYNC`] : des paramètres consécutifs, dont trois seulement sont connus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Synchro {
    /// Le profil actif.
    #[serde(rename = "selected")]
    pub choisi: u32,
    /// Écoulement du dernier espresso, mesuré par la machine.
    pub ecoulement_ms: u32,
    /// Espressos tirés depuis la dernière écriture d'un profil.
    pub espressos: Option<u32>,
    pub mots: Vec<u32>,
    pub hex: String,
}

pub fn decoder_synchro(valeur: &str) -> Result<Synchro, ReponseInvalide> {
    let octets = crate::decoder_base64(valeur).map_err(|_| TrameInvalide::Base64)?;
    let trame = trame_entiere(&octets)?;
    if trame[2] != COMMANDE_SYNC {
        return Err(ReponseInvalide::Commande(trame[2]));
    }
    let (Some(&parametre), charge) = (trame.get(4..6).and_then(|p| p.as_array()), trame.get(6..trame.len() - 2)) else {
        return Err(ReponseInvalide::Charge(0));
    };
    let parametre = u16::from_be_bytes(parametre);
    if parametre != PARAMETRE_SYNC {
        return Err(ReponseInvalide::Parametre(parametre));
    }
    let charge = charge.unwrap_or_default();
    let (mots, []) = charge.as_chunks::<4>() else { return Err(ReponseInvalide::Charge(charge.len())) };
    let mots: Vec<u32> = mots.iter().map(|&m| u32::from_be_bytes(m)).collect();
    let &[_, _, ecoulement_ms, _, choisi, ..] = mots.as_slice() else {
        return Err(ReponseInvalide::Charge(charge.len()));
    };
    Ok(Synchro { choisi, ecoulement_ms, espressos: mots.get(5).copied(), mots, hex: hexa(trame) })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Note {
    GrinderFiner,
    GrinderCoarser,
    TasteIgnored,
    GrinderClamped,
    AromaClamped,
    TemperatureClamped,
    BackendWouldFail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Ecarts {
    #[serde(rename = "grinder")]
    pub mouture: i8,
    pub temperature: i8,
    #[serde(rename = "aroma")]
    pub arome: i8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Affinage {
    #[serde(flatten)]
    pub reglages: Reglages,
    #[serde(rename = "deltas")]
    pub ecarts: Ecarts,
    #[serde(rename = "changed")]
    pub change: bool,
    pub notes: Vec<Note>,
}

/// La règle d'ajustement de De'Longhi, rejouée ici : aucun appel au cloud, rien n'est envoyé.
///
/// L'écoulement (en secondes) commande la mouture ; hors de 10 à 20 s, le goût est ignoré, car le
/// problème est mécanique. `crema` : claire, foncée, absente. `gout` : léger, équilibré, fort.
pub fn affiner(
    [mouture, temperature, arome]: [i64; 3],
    ecoulement: f64,
    crema: i64,
    gout: i64,
) -> Result<Affinage, Refus> {
    if !(0.0..=120.0).contains(&ecoulement) {
        return Err(Refus::Ecoulement);
    }
    let correction = |quoi, reponse| match reponse {
        1 => Ok(1),
        2 => Ok(0),
        3 => Ok(-1),
        _ => Err(Refus::Reponse(quoi)),
    };
    let (trop_rapide, trop_lent) = (ecoulement < 10.0, ecoulement >= 20.0);
    let correct = !trop_rapide && !trop_lent;
    let ecarts = Ecarts {
        mouture: i8::from(trop_lent) - i8::from(trop_rapide),
        temperature: correction("crema", crema)?,
        arome: correction("taste", gout)? * i8::from(correct),
    };
    let voulus = [
        mouture.saturating_add(ecarts.mouture.into()),
        temperature.saturating_add(ecarts.temperature.into()),
        arome.saturating_add(ecarts.arome.into()),
    ];
    let reglages = Reglages {
        mouture: MOUTURE.rogner(voulus[0]),
        temperature: TEMPERATURE.rogner(voulus[1]),
        arome: AROME.rogner(voulus[2]),
    };
    let rendus = [reglages.mouture, reglages.temperature, reglages.arome].map(i64::from);
    let notes = [
        (trop_rapide, Note::GrinderFiner),
        (trop_lent, Note::GrinderCoarser),
        (!correct && gout != 2, Note::TasteIgnored),
        (rendus[0] != voulus[0], Note::GrinderClamped),
        (rendus[2] != voulus[2], Note::AromaClamped),
        (rendus[1] != voulus[1], Note::TemperatureClamped),
        (correct && gout == 2, Note::BackendWouldFail),
    ];
    Ok(Affinage {
        reglages,
        ecarts,
        change: rendus != [mouture, temperature, arome],
        notes: notes.into_iter().filter_map(|(vrai, note)| vrai.then_some(note)).collect(),
    })
}

/// Le jour où De'Longhi a donné les huit réponses de [`composer`].
const RELEVE: &str = "2026-09-02";

/// Un premier réglage, pour un café jamais goûté.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrainNeuf {
    #[serde(flatten)]
    pub reglages: Reglages,
    pub source: &'static str,
    pub releve: &'static str,
    /// D'où vient chaque réglage.
    pub notes: [&'static str; 3],
}

/// Table relevée chez De'Longhi, pas une formule : `melange` vaut 1 (arabica) ou 2 (avec robusta),
/// `torrefaction` va de 1 (claire) à 4 (très foncée).
pub fn composer(melange: i64, torrefaction: i64) -> Result<GrainNeuf, Refus> {
    let (mouture, note_mouture) = match melange {
        1 => (4, "neufMoutureArabica"),
        2 => (3, "neufMoutureRobusta"),
        _ => return Err(Refus::Melange),
    };
    let (temperature, arome, note_temperature, note_arome) = match torrefaction {
        1 | 2 => (2, 4, "neufTempClaire", "neufAromeClaire"),
        3 | 4 => (1, 3, "neufTempFoncee", "neufAromeFoncee"),
        _ => return Err(Refus::Torrefaction),
    };
    Ok(GrainNeuf {
        reglages: Reglages { mouture, temperature, arome },
        source: "delonghi",
        releve: RELEVE,
        notes: [note_mouture, note_temperature, note_arome],
    })
}
