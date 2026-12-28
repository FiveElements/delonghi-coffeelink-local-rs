//! Les sommes de contrôle de la machine (`0xA3`) : ce qui a changé, sans tout relire.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::ecam::{TrameInvalide, hexa, sceller, trame_entiere};

pub const COMMANDE: u8 = 0xa3;
const PROFILS_MAX: usize = 10;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReponseInvalide {
    #[error(transparent)]
    Trame(#[from] TrameInvalide),
    #[error("commande inattendue 0x{0:02x}")]
    Commande(u8),
    #[error("nombre de profils invalide")]
    Profils,
}

/// À la forme que la version Node.js range en base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sommes {
    pub size: usize,
    /// Une somme par profil, à partir du premier.
    pub profiles: BTreeMap<usize, u16>,
    pub custom_recipes: u16,
    pub names: u16,
    pub hex: String,
}

/// Une lecture, sans effet sur la machine.
pub fn demande() -> [u8; 6] {
    sceller([0x0d, 0x05, COMMANDE, 0xf0, 0, 0])
}

/// # Errors
///
/// Une trame tronquée, corrompue ou sans profil est refusée en entier.
pub fn decoder(valeur: &str) -> Result<Sommes, ReponseInvalide> {
    let octets = crate::decoder_base64(valeur).map_err(|_| TrameInvalide::Base64)?;
    let trame = trame_entiere(&octets)?;
    if trame[2] != COMMANDE {
        return Err(ReponseInvalide::Commande(trame[2]));
    }
    // En-tête de 4 octets, un mot par profil, deux mots communs, CRC.
    let size = trame.len().saturating_sub(10) / 2;
    if !(1..=PROFILS_MAX).contains(&size) {
        return Err(ReponseInvalide::Profils);
    }
    let mots: Vec<u16> = trame[4..].as_chunks().0.iter().map(|m| u16::from_be_bytes(*m)).collect();
    Ok(Sommes {
        size,
        profiles: (1..).zip(mots[..size].iter().copied()).collect(),
        custom_recipes: mots[size],
        names: mots[size + 1],
        hex: hexa(trame),
    })
}

/// Ce qui a changé entre deux relevés rangés. Vide si l'un des deux manque.
pub fn differences(avant: Option<&Map<String, Value>>, apres: Option<&Map<String, Value>>) -> Vec<String> {
    let (Some(avant), Some(apres)) = (avant, apres) else { return Vec::new() };
    let communes = [("names", "noms"), ("customRecipes", "recettes perso")];
    let mut changes: Vec<String> =
        communes.iter().filter(|(cle, _)| avant.get(*cle) != apres.get(*cle)).map(|(_, nom)| (*nom).into()).collect();
    let anciennes = avant.get("profiles");
    for (profil, somme) in profils(apres) {
        if anciennes.and_then(|p| p.get(profil)) != Some(somme) {
            changes.push(format!("profil {profil}"));
        }
    }
    changes
}

/// Ce qui a changé depuis la dernière lecture complète ; `null` quand on ne sait pas.
pub fn perimees(reference: Option<&Map<String, Value>>, actuelles: Option<&Map<String, Value>>) -> Value {
    let Some(actuelles) = actuelles else { return Value::Null };
    let comparer = |ancienne: Option<&Value>, somme: Option<&Value>| match (ancienne, somme) {
        (Some(a), Some(b)) if !a.is_null() && !b.is_null() => Value::Bool(a != b),
        _ => Value::Null,
    };
    let commune = |cle: &str| comparer(reference.and_then(|r| r.get(cle)), actuelles.get(cle));
    let anciennes = reference.and_then(|r| r.get("profiles"));
    let par_profil: Map<_, _> = profils(actuelles)
        .map(|(profil, somme)| (profil.clone(), comparer(anciennes.and_then(|p| p.get(profil)), Some(somme))))
        .collect();
    json!({ "names": commune("names"), "customRecipes": commune("customRecipes"), "profiles": par_profil })
}

fn profils(releve: &Map<String, Value>) -> impl Iterator<Item = (&String, &Value)> {
    releve.get("profiles").and_then(Value::as_object).into_iter().flatten()
}
