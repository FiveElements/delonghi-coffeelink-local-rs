//! Paramètres et compteurs de la machine, lus par la commande `0xA2`. Sans effet de bord.

use crate::ecam::{TrameInvalide, sceller, trame_entiere};

pub const COMMANDE: u8 = 0xa2;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReponseInvalide {
    #[error(transparent)]
    Trame(#[from] TrameInvalide),
    #[error("commande inattendue 0x{0:02x}")]
    Commande(u8),
    #[error("aucune entrée")]
    Vide,
}

/// Demande `quantite` paramètres à partir de `id`.
pub fn demande(id: u16, quantite: u8) -> [u8; 9] {
    let [haut, bas] = id.to_be_bytes();
    sceller([0x0d, 0x08, COMMANDE, 0x0f, haut, bas, quantite, 0, 0])
}

/// Les couples (identifiant, valeur) d'une réponse. Tronquée ou corrompue, elle est refusée en
/// entier : des compteurs partiels passeraient pour lus.
pub fn decoder(valeur: &str) -> Result<Vec<(u16, u32)>, ReponseInvalide> {
    let octets = crate::decoder_base64(valeur).map_err(|_| TrameInvalide::Base64)?;
    let trame = trame_entiere(&octets)?;
    if trame[2] != COMMANDE {
        return Err(ReponseInvalide::Commande(trame[2]));
    }
    let entrees = trame.get(4..trame.len() - 2).unwrap_or_default();
    let releve: Vec<_> = entrees
        .as_chunks::<6>()
        .0
        .iter()
        .map(|&[a, b, valeur @ ..]| (u16::from_be_bytes([a, b]), u32::from_be_bytes(valeur)))
        .collect();
    if releve.is_empty() { Err(ReponseInvalide::Vide) } else { Ok(releve) }
}
