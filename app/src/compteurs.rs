//! Les compteurs enregistrés d'une machine, à la forme que l'API rend.
//!
//! Rien ici n'interroge la machine : un compteur jamais lu n'apparaît pas.

use coffeelink_core::catalogue::libelle;
use coffeelink_core::compteurs::{COMPTEURS, CONNUS, Sujet, convertir, portee, sens_du_mot};
use coffeelink_core::grains::PROPRIETE_SYNC;
use coffeelink_store::{Base, Propriete, Result, Statistique};
use serde_json::{Map, Value, json};

/// Les mots de la synchronisation des grains sont les paramètres 500 et suivants.
const PREMIER_MOT: u16 = 500;

pub struct Lus {
    pub numerotes: Vec<Statistique>,
    proprietes: Vec<Propriete>,
}

impl Lus {
    pub fn charger(base: &Base, machine: &str) -> Result<Self> {
        let donnees = base.machine(machine);
        Ok(Self { numerotes: donnees.statistiques()?, proprietes: donnees.proprietes()? })
    }

    fn propriete(&self, nom: &str) -> Option<&Propriete> {
        self.proprietes.iter().find(|p| p.nom == nom)
    }

    /// Les noms d'une portée qui valent d'être demandés, et leur nombre total.
    ///
    /// Un nom déjà connu absent ne l'est pas : chaque demande coûte une visite de la machine.
    pub fn a_demander(&self, nom: &str) -> Option<(Vec<&'static str>, usize)> {
        let mut noms = portee(nom)?;
        let total = noms.len();
        noms.retain(|n| self.propriete(n).is_none_or(|p| p.data.get("absent") != Some(&Value::Bool(true))));
        Some((noms, total))
    }

    pub fn vue_nommes(&self) -> Vec<Value> {
        let lus = COMPTEURS.iter().filter_map(|c| Some((c, self.propriete(c.propriete)?)));
        lus.map(|(c, p)| {
            let (cle, boisson) = match c.sujet {
                Sujet::Cle(cle) => (Some(cle), None),
                Sujet::Boisson(id) => (None, Some(id)),
            };
            let connue = boisson.and_then(libelle);
            let vrai = |champ: &str| p.data.get(champ) == Some(&Value::Bool(true));
            let brut = p.data.get("value");
            json!({
                "prop": c.propriete, "key": cle, "beverageId": boisson,
                "slug": connue.map(|(_, slug)| slug), "label": connue.map(|(libelle, _)| libelle),
                "source": c.source, "famille": c.famille,
                "absent": vrai("absent"), "illisible": vrai("illisible"),
                "raw": brut, "value": brut.and_then(Value::as_i64).map(|v| convertir(v, c.diviseur)),
                "unit": c.unite, "breakdown": p.data.get("breakdown"), "at": p.at,
            })
        })
        .collect()
    }

    pub fn vue_connus(&self) -> Vec<Value> {
        let lus = CONNUS.iter().filter_map(|c| Some((c, self.numerotes.iter().find(|s| s.id == i64::from(c.id))?)));
        lus.map(|(c, s)| {
            json!({
                "id": c.id, "key": c.cle, "raw": s.valeur, "value": convertir(s.valeur, c.diviseur),
                "unit": c.diviseur.map(|_| "L"), "at": s.at,
            })
        })
        .collect()
    }

    /// `null` tant que rien n'est lu : dix cases vides ressembleraient à dix zéros.
    pub fn vue_synchro(&self) -> Value {
        let Some(synchro) = self.propriete(PROPRIETE_SYNC) else { return Value::Null };
        let Some(mots) = synchro.data.get("mots").and_then(Value::as_array).filter(|m| !m.is_empty()) else {
            return Value::Null;
        };
        let vus = (PREMIER_MOT..).zip(mots).map(|(id, mot)| {
            let (cle, unite) = sens_du_mot(id).unzip();
            json!({ "id": id, "rang": id - PREMIER_MOT, "value": mot, "key": cle, "unit": unite.flatten() })
        });
        json!({ "prop": PROPRIETE_SYNC, "param": PREMIER_MOT, "at": synchro.at, "words": vus.collect::<Vec<_>>() })
    }
}

/// Le nombre de noms de chaque portée.
pub fn portees() -> Map<String, Value> {
    ["app", "tous"].into_iter().map(|p| (p.to_owned(), portee(p).map_or(0, |noms| noms.len()).into())).collect()
}
