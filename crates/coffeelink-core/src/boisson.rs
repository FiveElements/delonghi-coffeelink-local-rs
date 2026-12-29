//! Les trames qui agissent : préparer, arrêter, allumer, éteindre, choisir un profil.
//!
//! Port de `src/lib/trame-boisson.ts`. Rien n'est jamais rogné : une valeur qui ne tient pas dans sa
//! largeur est refusée, car tronquée elle ferait couler autre chose que ce qui a été confirmé.

use serde::{Deserialize, Serialize};

use crate::catalogue::Boisson;
use crate::ecam::{crc, sceller};
use crate::recettes::Borne;

/// Préparer, arrêter, enregistrer une recette : une seule commande, distinguée par son mode.
pub const COMMANDE: u8 = 0x83;

/// Le paramètre « ordre lait/café ».
const INVERSION: u8 = 12;

/// Flat white, cappuccino inversé, cortado, long black : leurs bornes n'admettent que 1, relevé sur
/// une ECAM réelle. Ne sert que tant que ces bornes n'ont pas été lues.
const TOUJOURS_INVERSES: [u8; 4] = [10, 15, 24, 25];

/// Les quantités (café, lait, eau chaude) occupent deux octets, tout le reste un seul.
pub const fn sur_deux_octets(parametre: u8) -> bool {
    matches!(parametre, 1 | 9 | 15)
}

/// Un paramètre de recette et la valeur demandée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reglage {
    pub id: u8,
    pub value: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    Enregistrer = 0,
    Preparer = 1,
    Arreter = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Action {
    Enregistrer = 1,
    Preparer = 2,
    /// Lait d'abord. Déborde sur le bit bas du profil : c'est ce que fait l'application officielle.
    PreparerInverse = 6,
}

impl Action {
    /// L'inversion ne se demande pas, elle se lit dans les réglages.
    pub fn pour(reglages: &[Reglage]) -> Self {
        let inverse = reglages.iter().any(|r| (r.id, r.value) == (INVERSION, 1));
        if inverse { Self::PreparerInverse } else { Self::Preparer }
    }

    /// L'action qui prépare cette boisson, même quand la demande tait l'ordre lait/café.
    ///
    /// La machine applique alors son réglage d'usine, mais c'est l'action qui le lui dit.
    pub fn de_preparation(boisson: &Boisson, bornes: Option<&[Borne]>, reglages: &[Reglage]) -> Self {
        if reglages.iter().any(|r| r.id == INVERSION) {
            return Self::pour(reglages);
        }
        let usine = bornes.and_then(|b| b.iter().find(|b| b.info.id == INVERSION)).map(|b| b.def == 1);
        let inverse = usine.unwrap_or_else(|| TOUJOURS_INVERSES.contains(&boisson.id));
        if inverse { Self::PreparerInverse } else { Self::Preparer }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    #[error("profil {0} invalide (ce modèle en a {1})")]
    Profil(u8, u8),
    #[error("paramètre {0} inconnu pour la boisson {1}")]
    Parametre(u8, u8),
    #[error("paramètre {0} donné deux fois")]
    Double(u8),
    #[error("bornes de cette boisson inconnues ou douteuses : la lire sur la machine avant de choisir ses réglages")]
    BornesInconnues,
    #[error("valeur {valeur} invalide pour « {nom} » : de {min} à {max} attendu")]
    HorsBornes { nom: String, valeur: u16, min: u16, max: u16 },
    #[error("valeur {1} trop grande pour le paramètre {0}")]
    Largeur(u8, u16),
    #[error("trop de réglages pour une seule trame")]
    TropLong,
}

/// Assemble la trame `0x83`. L'ordre des réglages est conservé.
pub fn trame(boisson: u8, profil: u8, mode: Mode, action: Action, reglages: &[Reglage]) -> Result<Vec<u8>, Refus> {
    if profil > 0x3f {
        return Err(Refus::Profil(profil, 0x3f));
    }
    let mut t = vec![0x0d, 0, COMMANDE, 0xf0, boisson, mode as u8];
    for r in reglages {
        t.push(r.id);
        if sur_deux_octets(r.id) {
            t.extend(r.value.to_be_bytes());
        } else {
            t.push(u8::try_from(r.value).map_err(|_| Refus::Largeur(r.id, r.value))?);
        }
    }
    t.push((profil << 2) | action as u8);
    t.extend([0, 0]);
    t[1] = u8::try_from(t.len() - 1).map_err(|_| Refus::TropLong)?;
    let fin = t.len() - 2;
    let controle = crc(&t).to_be_bytes();
    t[fin..].copy_from_slice(&controle);
    Ok(t)
}

/// La trame d'arrêt. Elle porte une boisson et un profil, mais aucun réglage.
pub fn arreter(boisson: u8, profil: u8) -> Result<Vec<u8>, Refus> {
    trame(boisson, profil, Mode::Arreter, Action::Preparer, &[])
}

/// Remplace la recette d'une boisson dans un profil. Persistant : rien ne coule.
pub fn enregistrer(boisson: u8, profil: u8, reglages: &[Reglage]) -> Result<Vec<u8>, Refus> {
    trame(boisson, profil, Mode::Enregistrer, Action::Enregistrer, reglages)
}

/// Allume la machine, qui lance alors un rinçage : de l'eau chaude coule.
pub fn allumer() -> [u8; 8] {
    sceller([0x0d, 0x07, 0x84, 0x0f, 0x02, 0x01, 0, 0])
}

pub fn eteindre() -> [u8; 8] {
    sceller([0x0d, 0x07, 0x84, 0x0f, 0x01, 0x01, 0, 0])
}

pub fn choisir_profil(profil: u8) -> [u8; 7] {
    sceller([0x0d, 0x06, 0xa9, 0xf0, profil, 0, 0])
}

/// Contrôle une demande de préparation avant qu'aucune trame n'existe.
///
/// La version Node.js ne contrôlait les bornes que dans la page : ici, une valeur que la machine n'a
/// pas déclarée ne part pas, d'où qu'elle vienne. Sans réglage, la machine applique les siens.
///
/// # Errors
///
/// Le premier réglage inacceptable.
pub fn verifier(
    boisson: &Boisson,
    profil: u8,
    profils: u8,
    bornes: Option<&[Borne]>,
    reglages: &[Reglage],
) -> Result<(), Refus> {
    if !(1..=profils).contains(&profil) {
        return Err(Refus::Profil(profil, profils));
    }
    for (i, r) in reglages.iter().enumerate() {
        if !boisson.ingredients.contains(&r.id) {
            return Err(Refus::Parametre(r.id, boisson.id));
        }
        if reglages[..i].iter().any(|d| d.id == r.id) {
            return Err(Refus::Double(r.id));
        }
        let bornes = bornes.ok_or(Refus::BornesInconnues)?;
        let borne = bornes.iter().find(|b| b.info.id == r.id).ok_or(Refus::BornesInconnues)?;
        let absent = composable(bornes) && valeur_absente(r.id, boisson.emplacement().is_some()) == Some(r.value);
        if !(borne.min..=borne.max).contains(&r.value) && !absent {
            let nom = borne.info.label.to_string();
            return Err(Refus::HorsBornes { nom, valeur: r.value, min: borne.min, max: borne.max });
        }
    }
    Ok(())
}

/// Les ingrédients : la quantité qui porte leur présence, puis les réglages qui n'ont de sens qu'avec eux.
pub(crate) const INGREDIENTS: [(u8, &[u8]); 3] = [(1, &[2, 4]), (9, &[12, 28]), (15, &[])];

/// La valeur qui dit « pas de cet ingrédient » : 0 pour une quantité, 255 pour une option.
///
/// La seconde n'a été relevée que dans les emplacements personnels.
pub(crate) fn valeur_absente(parametre: u8, emplacement: bool) -> Option<u16> {
    INGREDIENTS.iter().find_map(|(quantite, options)| {
        if *quantite == parametre { Some(0) } else { (emplacement && options.contains(&parametre)).then_some(255) }
    })
}

/// La machine laisse-t-elle choisir les ingrédients ? Oui si elle en déclare plusieurs sans donner de
/// quantité usuelle à aucun.
pub fn composable(bornes: &[Borne]) -> bool {
    let mut quantites = bornes.iter().filter(|b| INGREDIENTS.iter().any(|(q, _)| *q == b.info.id)).peekable();
    let plusieurs = quantites.clone().count() >= 2;
    plusieurs && quantites.all(|b| !(b.min..=b.max).contains(&b.def))
}
