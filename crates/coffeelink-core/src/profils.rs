//! Écrire les noms des profils et des recettes de la machine, et l'ordre des boissons d'un profil.
//!
//! Le pendant des lectures de [`crate::recettes`]. Tout est persistant : rien n'est rogné, une valeur
//! qui ne tient pas dans la trame est refusée.

use crate::ecam::sceller;
use crate::recettes::{NOMS_PROFILS, NOMS_RECETTES};

/// Longueur d'un nom, en unités UTF-16.
pub const NOM_MAX: usize = 10;
/// Nombre de boissons d'un ordre d'affichage.
pub const FAVORIS_MAX: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Famille {
    Profils,
    Recettes,
}

impl Famille {
    const fn commande(self) -> u8 {
        match self {
            Self::Profils => 0xa5,
            Self::Recettes => 0xab,
        }
    }

    /// La propriété à relire pour voir ce numéro. Les Striker en ont d'autres, et ne s'écrivent pas ici.
    pub const fn propriete(self, numero: u8) -> &'static str {
        let noms = match self {
            Self::Profils => NOMS_PROFILS,
            Self::Recettes => NOMS_RECETTES,
        };
        if numero < 4 { noms[0] } else { noms[1] }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    #[error("nom limité à {NOM_MAX} caractères")]
    NomTropLong,
    #[error("nom vide")]
    NomVide,
    #[error("{FAVORIS_MAX} boissons au maximum ({0} fournies)")]
    TropDeFavoris(usize),
}

/// Écrit un nom et son icône, qui voyagent ensemble. Les autres entrées ne changent pas.
///
/// Le pas de 21 octets est celui des machines classiques : décalé sur une Striker, il abîmerait les
/// noms suivants. Ne pas lui envoyer cette trame.
pub fn nommer(famille: Famille, numero: u8, nom: &str, icone: u8) -> Result<[u8; 29], Refus> {
    if nom.trim().is_empty() {
        return Err(Refus::NomVide);
    }
    if nom.encode_utf16().count() > NOM_MAX {
        return Err(Refus::NomTropLong);
    }
    let mut trame = [0; 29];
    trame[..6].copy_from_slice(&[0x0d, 28, famille.commande(), 0xf0, numero, numero]);
    for (case, unite) in trame[6..26].as_chunks_mut::<2>().0.iter_mut().zip(nom.encode_utf16()) {
        *case = unite.to_be_bytes();
    }
    trame[26] = icone;
    Ok(sceller(trame))
}

/// Écrit l'ordre des boissons d'un profil, complété de zéros.
pub fn favoris(profil: u8, ordre: &[u8]) -> Result<[u8; 19], Refus> {
    let mut trame = [0; 19];
    trame[..5].copy_from_slice(&[0x0d, 0x12, 0xad, 0xf0, profil]);
    trame[5..5 + FAVORIS_MAX].get_mut(..ordre.len()).ok_or(Refus::TropDeFavoris(ordre.len()))?.copy_from_slice(ordre);
    Ok(sceller(trame))
}
