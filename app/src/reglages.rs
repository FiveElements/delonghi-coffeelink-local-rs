//! Ce que la base sait des réglages d'une machine, et le contrôle de ce qu'on veut y écrire.

use coffeelink_core::catalogue::Catalogue;
use coffeelink_core::reglages::{self, Ordre, REGLAGES, Refus};
use coffeelink_runtime::Generation;
use coffeelink_store::{DonneesMachine, Objet, Result};
use serde_json::{Value, json};

/// D'où vient une valeur, dans les mots de la version Node.js, qui les range et les montre.
pub const SOURCE_PROPRIETE: &str = "propriété";
pub const SOURCE_TRAME: &str = "trame 0x95";
/// Ce que nous avons envoyé, pas ce que la machine a retenu.
pub const SOURCE_ECRITE: &str = "écrit (non relu)";

/// Au-delà, une option a pu être changée sur l'écran de la machine : la réécrire l'annulerait.
const FRAICHEUR: i64 = 10 * 60_000;

/// Les réglages connus d'une machine, par adresse.
pub struct Releve(Objet);

impl Releve {
    pub fn charger(machine: &DonneesMachine<'_>) -> Result<Self> {
        Ok(Self(machine.meta("reglages")?.unwrap_or_default()))
    }

    fn champ(&self, adresse: u16, champ: &str) -> Value {
        self.0.get(&adresse.to_string()).and_then(|r| r.get(champ)).cloned().unwrap_or_default()
    }

    fn valeur(&self, adresse: u16) -> Option<u32> {
        self.champ(adresse, "value").as_u64().and_then(|v| u32::try_from(v).ok())
    }

    /// Une valeur lue sur la machine, et récemment.
    fn sure(&self, adresse: u16, maintenant: i64) -> Option<u32> {
        let recente = self.champ(adresse, "at").as_i64().is_some_and(|at| maintenant.saturating_sub(at) < FRAICHEUR);
        self.valeur(adresse).filter(|_| recente && self.champ(adresse, "source") != SOURCE_ECRITE)
    }
}

/// Un modèle inconnu ne déclare rien : les drapeaux de celui qui le remplace ne disent rien de lui.
pub fn declare(catalogue: &Catalogue, drapeau: &str) -> bool {
    !catalogue.repli && catalogue.modele.autres.get(drapeau) == Some(&Value::Bool(true))
}

/// Réponse de `GET /api/settings`.
pub fn vue(releve: &Releve, catalogue: &Catalogue, generation: Generation, maintenant: i64) -> Value {
    let reglages = REGLAGES.iter().map(|r| {
        let valeur = releve.valeur(r.adresse);
        let mut vue = json!({
            "addr": r.adresse, "cle": r.cle, "label": r.nom, "value": valeur,
            "at": releve.champ(r.adresse, "at"), "source": releve.champ(r.adresse, "source"),
            "min": r.min, "max": r.max,
            "supporte": r.drapeau.map_or(!catalogue.repli, |d| declare(catalogue, d)),
            "prop": r.propriete(generation),
        });
        if !r.bits.is_empty() {
            let bits = r.bits.iter().map(|b| {
                json!({
                    "cle": b.cle, "label": b.nom, "bit": b.bit, "value": valeur.map(|v| b.est_actif(v)),
                    "inverse": b.inverse, "supporte": declare(catalogue, b.drapeau),
                })
            });
            vue["bits"] = bits.collect();
            // Écrire une option réécrit ses voisines : il faut les avoir lues il y a peu.
            vue["fresh"] = releve.sure(r.adresse, maintenant).is_some().into();
        }
        vue
    });
    json!({
        "reglages": reglages.collect::<Vec<_>>(),
        "model": (!catalogue.repli).then_some(catalogue.cle),
        "modelName": (!catalogue.repli).then(|| catalogue.modele.autres.get("name")).flatten(),
    })
}

pub fn preparer(
    releve: &Releve,
    catalogue: &Catalogue,
    cle: &str,
    valeur: Option<i64>,
    actif: Option<bool>,
    maintenant: i64,
) -> std::result::Result<Ordre, Refus> {
    reglages::preparer(cle, valeur, actif, |d| declare(catalogue, d), |a| releve.sure(a, maintenant))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use coffeelink_core::catalogue::catalogue;
    use coffeelink_store::Base;

    use super::*;

    /// Signal sonore et économie d'énergie actifs, relevés à la date 1000.
    fn releve(source: &str) -> Releve {
        let base = Base::en_memoire().unwrap();
        base.machine("m1").noter_reglages(&[(63, 0x14)], source, 1000).unwrap();
        Releve::charger(&base.machine("m1")).unwrap()
    }

    #[test]
    fn une_option_ne_s_ecrit_que_sur_une_lecture_recente() {
        let eteindre = |releve: &Releve, maintenant| {
            preparer(releve, &catalogue(Some("17055")), "buzzer", None, Some(false), maintenant).map(|o| o.valeur())
        };
        assert_eq!(eteindre(&releve(SOURCE_PROPRIETE), 2000), Ok(0x10), "l'autre option ne bouge pas");
        assert!(matches!(eteindre(&releve(SOURCE_PROPRIETE), 1000 + FRAICHEUR), Err(Refus::NonLu(_))));
        assert!(matches!(eteindre(&releve(SOURCE_ECRITE), 2000), Err(Refus::NonLu(_))), "jamais relu");
        assert!(matches!(eteindre(&Releve(Objet::new()), 2000), Err(Refus::NonLu(_))));
    }

    #[test]
    fn un_modele_inconnu_ne_declare_rien() {
        for cle in [None, Some("17069")] {
            let c = catalogue(cle);
            let refus = preparer(&releve(SOURCE_TRAME), &c, "autoOff", Some(3), None, 2000);
            assert!(matches!(refus, Err(Refus::NonDeclare(_))));
            let vue = vue(&releve(SOURCE_TRAME), &c, Generation::Classic, 2000);
            assert!(vue["reglages"].as_array().unwrap().iter().all(|r| r["supporte"] == false));
            assert_eq!(vue["model"], Value::Null);
        }
    }
}
