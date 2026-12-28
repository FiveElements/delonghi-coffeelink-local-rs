//! Reporter une recette d'ici dans un emplacement personnel de la machine.
//!
//! Port de `src/lib/transfert.ts`. Ce que l'emplacement ne déclare pas ne part pas, et se dit. Un
//! ingrédient que la recette n'a pas est écrit **absent** : l'omettre laisserait celui de la recette
//! précédente. Ce qui n'est pas un ingrédient (« visible »…) est omis : la machine garde le sien.

use crate::boisson::{INGREDIENTS, Reglage, valeur_absente};

const EAU_CHAUDE: u8 = 15;
const TEMPERATURE_THE: u8 = 13;
/// Écrit dans une option dont l'ingrédient est absent.
const SANS_OBJET: u16 = 255;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Dans l'ordre où l'emplacement déclare ses réglages.
    pub reglages: Vec<Reglage>,
    /// Ce que l'emplacement ne peut pas recevoir.
    pub retires: Vec<Reglage>,
    /// Les quantités écrites absentes.
    pub absents: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    #[error("un emplacement perso ne déclare ni eau chaude ni thé : cette recette ne peut pas y être transférée")]
    EauChaude,
    #[error("cette recette n'a aucun ingrédient que l'emplacement puisse recevoir")]
    Rien,
}

impl Refus {
    /// La clé que l'API rend.
    pub const fn cle(self) -> &'static str {
        match self {
            Self::EauChaude => "hotWaterNotInCustomSlot",
            Self::Rien => "nothingTransferable",
        }
    }
}

/// `declares` : les réglages que l'emplacement accepte.
pub fn planifier(recette: &[Reglage], declares: &[u8]) -> Result<Plan, Refus> {
    let retires: Vec<_> = recette.iter().filter(|r| !declares.contains(&r.id)).copied().collect();
    let mut plan = Plan { reglages: Vec::new(), retires, absents: Vec::new() };
    for &id in declares {
        if let Some(r) = recette.iter().rfind(|r| r.id == id) {
            plan.reglages.push(*r);
        } else if let Some(value) = valeur_absente(id, true) {
            plan.reglages.push(Reglage { id, value });
            if est_quantite(id) {
                plan.absents.push(id);
            }
        }
    }
    if plan.reglages.iter().any(|r| est_quantite(r.id) && r.value > 0) {
        return Ok(plan);
    }
    let eau = plan.retires.iter().any(|r| [EAU_CHAUDE, TEMPERATURE_THE].contains(&r.id));
    Err(if eau { Refus::EauChaude } else { Refus::Rien })
}

impl Plan {
    /// Les options restées « sans objet » alors que leur ingrédient est présent.
    ///
    /// La version Node.js les envoie ainsi. La machine n'a jamais été vue avec une telle valeur : on
    /// préfère ne pas la lui écrire.
    pub fn options_manquantes(&self) -> Vec<u8> {
        let valeur = |id: u8| self.reglages.iter().find(|r| r.id == id).map(|r| r.value);
        let presents = INGREDIENTS.iter().filter(|(quantite, _)| valeur(*quantite).is_some_and(|v| v > 0));
        presents.flat_map(|(_, options)| *options).copied().filter(|&o| valeur(o) == Some(SANS_OBJET)).collect()
    }
}

fn est_quantite(id: u8) -> bool {
    INGREDIENTS.iter().any(|(quantite, _)| *quantite == id)
}
