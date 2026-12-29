//! Les jetons d'accès MCP : ce qu'ils ouvrent, et comment les reconnaître.
//!
//! Le jeton lui-même n'existe qu'à sa création. La base n'en garde que l'empreinte, la même que la
//! version Node.js : un jeton créé par l'une ouvre l'autre.

use std::fmt::Write;

use coffeelink_store::{Base, Jeton, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const LECTURE: &[&str] = &["lecture"];
const TOUT: &[&str] = &["lecture", "action"];

/// Ce qu'un jeton peut ouvrir : une portée s'écrit `catégorie:nature`.
pub const CATEGORIES: [(&str, &[&str]); 7] = [
    ("statut", LECTURE),
    ("journal", TOUT),
    ("boissons", TOUT),
    ("profils", TOUT),
    ("grains", TOUT),
    ("recettes", TOUT),
    ("reglages", TOUT),
];

/// La date du dernier usage est indicative : au plus une écriture par minute.
const PAS_USAGE: i64 = 60_000;

/// 62 signes possibles à chaque place : plus de 250 bits.
const LONGUEUR: usize = 43;

pub fn portee_valide(portee: &str) -> bool {
    portee
        .split_once(':')
        .is_some_and(|(categorie, nature)| CATEGORIES.iter().any(|(c, n)| *c == categorie && n.contains(&nature)))
}

fn empreinte(jeton: &str) -> String {
    Sha256::digest(jeton).iter().fold(String::with_capacity(64), |mut hexa, octet| {
        let _ = write!(hexa, "{octet:02x}");
        hexa
    })
}

/// Crée un jeton et rend sa fiche, seule occasion de lire `token`.
pub fn creer(base: &Base, nom: &str, portees: &[String], at: i64) -> Result<Value> {
    let jeton = laravel::str::random(LONGUEUR);
    let id = base.creer_jeton(nom, &empreinte(&jeton), &json!(portees).to_string(), at)?;
    Ok(json!({ "id": id, "name": nom, "token": jeton, "scopes": portees, "createdAt": at }))
}

/// Les portées qu'ouvre ce jeton. `None` : inconnu, ou révoqué.
pub fn ouvrir(base: &Base, jeton: &str, at: i64) -> Result<Option<Vec<String>>> {
    let Some(connu) = base.jeton_par_empreinte(&empreinte(jeton))?.filter(|j| j.revoque.is_none()) else {
        return Ok(None);
    };
    // Une horloge qui a reculé compte comme un nouvel usage.
    if connu.utilise.is_none_or(|le| !(0..PAS_USAGE).contains(&at.saturating_sub(le)))
        && let Err(erreur) = base.noter_usage_jeton(connu.id, at)
    {
        laravel::report(erreur);
    }
    Ok(Some(portees(&connu)))
}

/// Illisibles, elles n'ouvrent rien.
fn portees(jeton: &Jeton) -> Vec<String> {
    serde_json::from_str(&jeton.portees).unwrap_or_default()
}

pub fn vue(jeton: &Jeton) -> Value {
    json!({
        "id": jeton.id, "name": jeton.nom, "scopes": portees(jeton),
        "createdAt": jeton.cree, "lastUsedAt": jeton.utilise, "revokedAt": jeton.revoque,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use coffeelink_store::Base;

    use super::{PAS_USAGE, creer, empreinte, ouvrir, portee_valide};

    #[test]
    fn l_empreinte_est_celle_de_node() {
        // createHash("sha256").update("abc", "utf8").digest("hex")
        assert_eq!(empreinte("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn seules_les_portees_connues_valent() {
        for oui in ["statut:lecture", "boissons:action"] {
            assert!(portee_valide(oui), "{oui}");
        }
        for non in ["statut:action", "boissons", "boissons:", "boissons:action:x", "machines:lecture", ""] {
            assert!(!portee_valide(non), "{non}");
        }
    }

    #[test]
    fn un_jeton_ouvre_jusqu_a_sa_revocation() {
        let base = Base::en_memoire().unwrap();
        let cree = creer(&base, "essai", &["grains:lecture".into()], 1).unwrap();
        let jeton = cree["token"].as_str().unwrap();
        assert_eq!(jeton.len(), 43);
        assert_eq!(ouvrir(&base, "autre", 2).unwrap(), None);
        assert_eq!(ouvrir(&base, jeton, 2).unwrap(), Some(vec!["grains:lecture".into()]));
        assert_eq!(base.jetons().unwrap()[0].utilise, Some(2));
        for (at, note) in [(2 + PAS_USAGE - 1, 2), (2 + PAS_USAGE, 2 + PAS_USAGE), (3, 3), (2, 2)] {
            assert!(ouvrir(&base, jeton, at).unwrap().is_some());
            assert_eq!(base.jetons().unwrap()[0].utilise, Some(note), "usage à {at}");
        }
        assert!(base.revoquer_jeton(cree["id"].as_i64().unwrap(), 3).unwrap());
        assert_eq!(ouvrir(&base, jeton, 4).unwrap(), None);
        assert_eq!(base.jetons().unwrap()[0].utilise, Some(2), "un refus n'est pas un usage");
    }
}
