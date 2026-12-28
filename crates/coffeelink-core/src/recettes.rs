//! Ce que la machine publie de ses recettes, de ses profils et de son modèle.
//!
//! Une propriété est reconnue à l'octet de commande de sa trame, pas à son nom. Les données rendues ont
//! la forme que la version Node.js range en base.

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::boisson::sur_deux_octets;
use crate::catalogue::{Info, info};
use crate::ecam::{TrameInvalide, hexa, trame_entiere};

/// La propriété qui porte le numéro de série, d'où se déduit le modèle.
pub const SERIE: &str = "d270_serialnumber";

/// Noms des profils puis des recettes personnelles, sous leurs formes classique et Striker.
pub const NOMS_PROFILS: [&str; 4] =
    ["d034_profiles_1_3", "d035_profiles_4_5", "d051_profile_name1_3", "d052_profile_name4"];
pub const NOMS_RECETTES: [&str; 4] =
    ["d036_recipe_custom_name_1_3", "d037_recipe_custom_name_4_5", "d053_custom_name_13", "d054_custom_name_46"];

/// Les propriétés qui peuvent porter l'ordre d'affichage d'un profil, la préférée d'abord.
pub fn ordres(profil: u8) -> Vec<String> {
    let mut noms = vec![format!("d{}_{profil}_rec_priority", 260 + u16::from(profil))];
    if profil <= 4 {
        noms.push(format!("d{}_favorite_priority_{profil}", 264 + u16::from(profil)));
    }
    noms
}

/// La famille d'une propriété de profil, d'après son seul nom.
pub fn famille(nom: &str) -> Option<&'static str> {
    if NOMS_PROFILS.contains(&nom) {
        Some("profileNames")
    } else if NOMS_RECETTES.contains(&nom) {
        Some("customNames")
    } else {
        (1..=5).any(|p| ordres(p).iter().any(|o| o == nom)).then_some("priority")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Borne {
    #[serde(flatten)]
    pub info: Info,
    pub min: u16,
    pub def: u16,
    pub max: u16,
}

/// Une propriété décodée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lue {
    pub genre: &'static str,
    pub data: Map<String, Value>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Illisible {
    #[error(transparent)]
    Trame(#[from] TrameInvalide),
    #[error("numéro de série : {0}")]
    Serie(&'static str),
}

/// Décode ce que la machine vient d'envoyer. `None` : la propriété n'est pas de celles de ce module.
///
/// # Errors
///
/// Une trame tronquée ou corrompue est refusée en entier : à moitié lue, elle resterait plausible.
pub fn decoder(nom: &str, valeur: &str) -> Result<Option<Lue>, Illisible> {
    if valeur.is_empty() {
        // Réponse vide : la propriété n'existe pas sur ce modèle, ce qui n'est pas « jamais lue ».
        return Ok(famille(nom).map(|genre| lue(genre, json!({ "absent": true }))));
    }
    let Ok(octets) = crate::decoder_base64(valeur) else { return Ok(None) };
    if nom == SERIE {
        return identifier(&octets).map(Some);
    }
    let (Some(0xd0 | 0x0d), Some(&commande)) = (octets.first(), octets.get(2)) else { return Ok(None) };
    // La plus petite trame de chaque sorte : aucun décodeur ne lit alors hors de la sienne.
    let (minimum, lire): (usize, fn(&[u8]) -> Lue) = match commande {
        0xb0 => (7, bornes),
        0xa8 => (7, priorites),
        0xa6 => (8, valeurs),
        0xa4 => (8, |t| noms("profileNames", t)),
        0xaa => (8, |t| noms("customNames", t)),
        _ => return Ok(None),
    };
    let trame = trame_entiere(&octets)?;
    if trame.len() < minimum {
        return Err(TrameInvalide::TropCourte(trame.len()).into());
    }
    Ok(Some(lire(trame)))
}

fn lue(genre: &'static str, data: Value) -> Lue {
    let Value::Object(data) = data else { unreachable!("toujours un objet littéral") };
    Lue { genre, data }
}

/// Une valeur d'un ou deux octets, et ce qui la suit.
fn valeur(id: u8, reste: &[u8]) -> Option<(u16, &[u8])> {
    if sur_deux_octets(id) {
        reste.split_first_chunk().map(|(v, r)| (u16::from_be_bytes(*v), r))
    } else {
        reste.split_first().map(|(v, r)| (u16::from(*v), r))
    }
}

/// Les bornes d'une trame `0xB0`, et si la lecture est tombée juste sur la fin.
fn lire_bornes(mut reste: &[u8]) -> (Vec<Borne>, bool) {
    let mut bornes = Vec::new();
    let mut suivante = |reste: &mut &[u8]| {
        let (&id, r) = reste.split_first()?;
        let (min, r) = valeur(id, r)?;
        let (def, r) = valeur(id, r)?;
        let (max, r) = valeur(id, r)?;
        *reste = r;
        bornes.push(Borne { info: info(id), min, def, max });
        Some(())
    };
    while suivante(&mut reste).is_some() {}
    (bornes, reste.is_empty())
}

fn bornes(t: &[u8]) -> Lue {
    let (params, exact) = lire_bornes(&t[5..t.len() - 2]);
    lue("bounds", json!({ "beverageId": t[4], "profileId": null, "exact": exact, "params": params, "hex": hexa(t) }))
}

fn valeurs(t: &[u8]) -> Lue {
    let mut reste = &t[6..t.len() - 2];
    let mut params = Vec::new();
    while let Some((&id, r)) = reste.split_first()
        && let Some((v, r)) = valeur(id, r)
    {
        let i = info(id);
        params.push(json!({ "id": id, "name": i.name, "label": i.label, "unit": i.unit, "kind": i.kind, "value": v }));
        reste = r;
    }
    lue(
        "values",
        json!({ "beverageId": t[5], "profileId": t[4], "exact": reste.is_empty(), "params": params, "hex": hexa(t) }),
    )
}

/// Vingt octets de nom, un d'icône. La variante Striker en a un de plus, qui n'a jamais été relevée.
const PAS: usize = 21;

fn noms(genre: &'static str, t: &[u8]) -> Lue {
    let (premier, dernier) = (t[4], t[5]);
    let annonces = (usize::from(dernier) + 1).saturating_sub(usize::from(premier));
    let blocs = t[6..t.len() - 2].as_chunks::<PAS>().0;
    let entrees: Vec<_> = blocs
        .iter()
        .take(annonces)
        .map(|bloc| json!({ "name": texte(&bloc[..PAS - 1]), "icon": bloc[PAS - 1], "mug": null }))
        .collect();
    lue(
        genre,
        json!({
            "first": premier, "last": dernier, "stride": PAS, "offset": 6,
            "exact": annonces > 0 && annonces == blocs.len(), "entries": entrees, "hex": hexa(t),
        }),
    )
}

/// De l'UTF-16 gros-boutiste complété de zéros. `None` si tout est à zéro.
fn texte(octets: &[u8]) -> Option<String> {
    let mots: Vec<_> = octets.as_chunks().0.iter().map(|m| u16::from_be_bytes(*m)).collect();
    let fin = mots.iter().rposition(|&m| m != 0)?;
    Some(String::from_utf16_lossy(&mots[..=fin]).trim().to_owned())
}

fn priorites(t: &[u8]) -> Lue {
    lue("priority", json!({ "profileId": t[4], "beverageIds": &t[5..t.len() - 2], "hex": hexa(t) }))
}

/// Le modèle est dans le numéro de série : ses chiffres 2 à 6 sont la clé des tables.
fn identifier(octets: &[u8]) -> Result<Lue, Illisible> {
    let ascii = octets.get(6..).unwrap_or_default().iter().take_while(|o| (0x20..=0x7e).contains(*o));
    let serie: String = ascii.map(|&o| char::from(o)).collect();
    let serie = serie.trim();
    let cle = serie.get(1..6).ok_or(Illisible::Serie("trop court"))?;
    if !cle.bytes().all(|o| o.is_ascii_digit()) {
        return Err(Illisible::Serie("le modèle n'y est pas"));
    }
    let suffixe: String = serie.chars().skip(17).take(2).collect();
    Ok(lue(
        "serialNumber",
        json!({ "serial": serie, "machineName": format!("D{cle}{suffixe}"), "modelKey": cle, "hex": hexa(octets) }),
    ))
}

/// Relit les bornes telles qu'elles sont rangées. `None` si la lecture était douteuse.
pub fn bornes_rangees(data: &Map<String, Value>) -> Option<Vec<Borne>> {
    if data.get("exact") != Some(&Value::Bool(true)) {
        return None;
    }
    let nombre = |p: &Value, champ: &str| u16::try_from(p.get(champ)?.as_u64()?).ok();
    data.get("params")?
        .as_array()?
        .iter()
        .map(|p| {
            let id = u8::try_from(p.get("id")?.as_u64()?).ok()?;
            Some(Borne { info: info(id), min: nombre(p, "min")?, def: nombre(p, "def")?, max: nombre(p, "max")? })
        })
        .collect()
}
