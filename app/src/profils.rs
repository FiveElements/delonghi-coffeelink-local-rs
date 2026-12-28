//! Les emplacements personnels d'une machine, et les recettes d'ici qu'ils peuvent recevoir.

use coffeelink_core::boisson::{Refus as RefusBoisson, Reglage};
use coffeelink_core::catalogue::{Boisson, info};
use coffeelink_core::profils::Famille;
use coffeelink_core::transfert::{self, Plan, planifier};
use serde_json::{Value, json};

use crate::boissons::Lu;

/// Pourquoi une recette n'entre pas dans un emplacement.
#[derive(Debug)]
pub struct Refus {
    /// La clé que l'API rend.
    pub cle: &'static str,
    pub message: String,
}

impl From<transfert::Refus> for Refus {
    fn from(refus: transfert::Refus) -> Self {
        Self { cle: refus.cle(), message: refus.to_string() }
    }
}

impl From<RefusBoisson> for Refus {
    fn from(refus: RefusBoisson) -> Self {
        let cle = if refus == RefusBoisson::BornesInconnues { "boundsNotRead" } else { "outOfTarget" };
        Self { cle, message: format!("emplacement : {refus}") }
    }
}

/// La boisson qui occupe un emplacement personnel.
pub fn emplacement(lu: &Lu, numero: u8) -> Option<&Boisson> {
    lu.catalogue.boissons.iter().find(|b| b.emplacement() == Some(usize::from(numero)))
}

/// L'icône lue sur la machine : elle s'écrit avec le nom, et ne s'invente pas.
pub fn icone(lu: &Lu, famille: Famille, numero: u8) -> Option<u8> {
    let liste = match famille {
        Famille::Profils => "profiles",
        Famille::Recettes => "customs",
    };
    let rang = usize::from(numero.checked_sub(1)?);
    u8::try_from(lu.vue_profils()[liste][rang]["icon"].as_u64()?).ok()
}

/// Ce qui partirait pour reporter ces réglages dans un emplacement.
///
/// La version Node.js laissait passer une valeur hors des bornes de l'emplacement : ici, elle ne part pas.
pub fn transferer(lu: &Lu, cible: &Boisson, profil: u8, reglages: &[Reglage]) -> Result<Plan, Refus> {
    let plan = planifier(reglages, cible.ingredients)?;
    if let Some(&option) = plan.options_manquantes().first() {
        let nom = info(option).label;
        let message = format!(
            "la recette ne dit rien de « {nom} », que l'emplacement attend : la refaire à partir d'une recette perso"
        );
        return Err(Refus { cle: "missingOption", message });
    }
    lu.verifier(cible, profil, &plan.reglages)?;
    Ok(plan)
}

/// Ajoute à chaque recette les emplacements qui l'accepteraient, et la liste de tous les emplacements.
pub fn ajouter_transferts(lu: &Lu, vue: &mut Value) {
    let customs = lu.vue_profils()["customs"].take();
    let emplacements: Vec<_> = customs
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let numero = u8::try_from(c["slot"].as_u64()?).ok()?;
            let boisson = emplacement(lu, numero)?;
            Some((boisson, json!({ "id": boisson.id, "slot": numero, "name": c["name"], "icon": c["icon"] })))
        })
        .collect();
    for recette in vue["recipes"].as_array_mut().into_iter().flatten() {
        let reglages: Option<Vec<Reglage>> = serde_json::from_value(recette["recipe"]["params"].clone()).ok();
        let profil = recette["recipe"]["profileId"].as_u64().and_then(|p| u8::try_from(p).ok()).unwrap_or(1);
        let mut refus = None;
        let mut ouverts = Vec::new();
        for (boisson, e) in &emplacements {
            match transferer(lu, boisson, profil, reglages.as_deref().unwrap_or_default()) {
                Ok(plan) => {
                    let mut e = e.clone();
                    // Une quantité nulle dit « absent » : ne pas la transférer ne perd rien.
                    let perdus = plan.retires.iter().filter(|r| r.value > 0);
                    e["retires"] = perdus.clone().map(|r| r.id).collect();
                    e["retiresLabels"] = perdus.map(|r| info(r.id).label).collect();
                    ouverts.push(e);
                }
                Err(motif) => refus = refus.or(Some(motif)),
            }
        }
        let refus = refus.filter(|_| ouverts.is_empty());
        let raison = refus.as_ref().map(|r| r.cle).or(ouverts.is_empty().then_some("noCustomSlot"));
        recette["transfert"] = json!({
            "possible": !ouverts.is_empty(), "raison": raison, "message": refus.map(|r| r.message),
            "emplacements": ouverts,
        });
    }
    vue["slots"] = emplacements.into_iter().map(|(_, e)| e).collect();
}
