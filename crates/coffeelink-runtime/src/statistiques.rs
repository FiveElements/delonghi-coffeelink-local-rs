//! Les compteurs et les sommes de contrôle : ce qu'on en demande, et ce qui en revient.

use coffeelink_core::ecam::{commande, hexa, octets_bruts};
use coffeelink_core::grains::PROPRIETE_SYNC;
use coffeelink_core::recettes::Lue;
use coffeelink_core::taches::{Attente, DELAI_PROPRIETE, DELAI_REPONSE, Enfilee, Genre, Pas, Rang, Tache, VueFile};
use coffeelink_core::{compteurs, parametres, sommes};
use serde::Serialize;
use serde_json::{Value, json};

use crate::boissons::Envoi;
use crate::depot::Contenu;
use crate::etat::EtatMachine;
use crate::machine::Machine;
use crate::{Refus, Runtime, Sens, dater, millis};

const RELEVE: &str = "Lecture des compteurs";

/// Où en est la lecture des compteurs numérotés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Releve {
    #[serde(rename = "remaining")]
    pub reste: usize,
    pub total: usize,
}

impl Releve {
    /// Déduit de la file, seule à savoir où en est la machine. Un pas sans réponse y est ajouté de nouveau.
    pub fn de(file: &VueFile) -> Option<Self> {
        let t = file.encours.as_ref().filter(|t| t.label == RELEVE)?;
        let passes = t.faits + t.repris + t.non_lus;
        Some(Self { reste: t.total.saturating_sub(passes), total: t.total.saturating_sub(t.repris) })
    }
}

fn lecture_de(nom: &str) -> Pas {
    Pas::new(nom, Attente::Propriete, DELAI_PROPRIETE)
}

impl Runtime {
    /// Demande des compteurs, par plages (premier identifiant, quantité). Sans effet sur la machine.
    ///
    /// La machine énumère : un identifiant absent rend les suivants qui existent, dix au plus par
    /// réponse. `synchro` joint les mesures des grains : elles datent alors du même passage.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_statistiques(&self, id: Option<&str>, plages: &[(u16, u8)], synchro: bool) -> Result<Enfilee, Refus> {
        let releves = plages.iter().map(|&(premier, quantite)| {
            let trame = dater(&parametres::demande(premier, quantite));
            let attente = Attente::Reponse { trame, commande: parametres::COMMANDE };
            Pas::new(format!("Compteurs {premier} (+{quantite})"), attente, DELAI_REPONSE)
        });
        let pas = releves.chain(synchro.then(|| lecture_de(PROPRIETE_SYNC))).collect();
        // Sans la synchro dans la clé, une demande qui la veut se fondrait dans une autre qui l'omet.
        let cle = format!("stats:{plages:?}{}", if synchro { "+sync" } else { "" });
        self.demander(id, Tache::new(RELEVE, Rang::LectureBasse, Genre::Lecture, pas).avec_cle(cle))
    }

    /// Demande des compteurs par leur nom, un par visite. Sans effet sur la machine.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_compteurs_nommes(&self, id: Option<&str>, portee: &str, noms: &[&str]) -> Result<Enfilee, Refus> {
        let pas = noms.iter().map(|nom| lecture_de(nom)).collect();
        let libelle = format!("Compteurs nommés ({})", noms.len());
        let tache = Tache::new(libelle, Rang::LectureBasse, Genre::Lecture, pas);
        self.demander(id, tache.avec_cle(format!("compteurs:{portee}")))
    }

    /// Demande les sommes de contrôle. Sans effet sur la machine.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_sommes(&self, id: Option<&str>) -> Result<Envoi, Refus> {
        let trame = sommes::demande();
        let attente = Attente::Reponse { trame: dater(&trame), commande: sommes::COMMANDE };
        let pas = vec![Pas::new("Sommes de contrôle", attente, DELAI_REPONSE)];
        let tache = Tache::new("Sommes de contrôle", Rang::Lecture, Genre::Lecture, pas).avec_cle("checksums");
        Ok(Envoi { trame: trame.to_vec(), enfilee: self.demander(id, tache)? })
    }
}

/// Traite une propriété qui compte quelque chose ; rend faux sinon.
pub(crate) fn recevoir(machine: &Machine, e: &mut EtatMachine, nom: &str, valeur: &str) -> bool {
    if compteurs::nomme(nom).is_some() {
        let (data, resume) = compteur(valeur);
        e.file.propriete_recue(nom, millis());
        e.noter(Sens::Entrant, "compteurs", format!("{nom} {resume}"));
        deposer(machine, nom, "counter", data);
        return true;
    }
    // Celle-là conclut un pas de la file d'après sa commande, pas d'après son nom.
    if nom == "data_response" {
        return false;
    }
    // Une réponse porte 0xD0. L'écho de nos propres demandes revient aussi, et ne contient rien.
    if octets_bruts(valeur).is_none_or(|octets| octets[0] != 0xd0) {
        return false;
    }
    match commande(valeur) {
        Some(parametres::COMMANDE) => recevoir_releve(machine, e, valeur),
        Some(sommes::COMMANDE) => recevoir_sommes(machine, e, valeur),
        _ => return false,
    }
    e.file.propriete_recue(nom, millis());
    true
}

/// À la forme que la version Node.js range en base. Vide : ce modèle n'a pas ce compteur.
fn compteur(valeur: &str) -> (Value, String) {
    if valeur.is_empty() {
        return (json!({ "absent": true }), "absent sur ce modèle".into());
    }
    match compteurs::lire(valeur) {
        Some(lu) => {
            (json!({ "value": lu.valeur, "breakdown": lu.detail, "brut": valeur }), format!("vaut {}", lu.valeur))
        }
        None => (json!({ "illisible": true, "brut": valeur }), "illisible".into()),
    }
}

pub(crate) fn recevoir_releve(machine: &Machine, e: &mut EtatMachine, valeur: &str) {
    match parametres::decoder(valeur) {
        Ok(releve) => {
            e.noter(Sens::Entrant, "compteurs", format!("{} valeur(s) lue(s)", releve.len()));
            machine.deposer(Contenu::Statistiques(releve));
        }
        Err(erreur) => e.noter(Sens::Entrant, "compteurs", format!("refusés ({erreur})")),
    }
}

pub(crate) fn recevoir_sommes(machine: &Machine, e: &mut EtatMachine, valeur: &str) {
    match sommes::decoder(valeur) {
        Ok(releve) => {
            e.noter(Sens::Entrant, "sommes", format!("{} profil(s)", releve.size));
            machine.deposer(Contenu::Sommes(releve));
        }
        Err(erreur) => e.noter(Sens::Entrant, "sommes", format!("refusées ({erreur})")),
    }
}

/// Ce que personne ne sait décoder est gardé tel quel : c'est ce qui permettra de le comprendre.
pub(crate) fn recevoir_inconnue(machine: &Machine, e: &mut EtatMachine, nom: &str, valeur: &str) {
    if valeur.is_empty() {
        e.noter(Sens::Entrant, "propriété", format!("{nom} absente sur ce modèle"));
        return;
    }
    // L'écho de nos propres demandes n'apprend rien sur la machine.
    if nom == machine.config.generation.propriete_demande() {
        e.noter(Sens::Entrant, "propriété", format!("{nom} : écho d'une demande"));
        return;
    }
    e.noter(Sens::Entrant, "propriété", format!("{nom} gardée sans être décodée"));
    let data = match octets_bruts(valeur) {
        Some(octets) => json!({ "cmd": octets[2], "hex": hexa(&octets) }),
        None => json!({ "cmd": null, "valeur": valeur }),
    };
    deposer(machine, nom, "unknown", data);
}

fn deposer(machine: &Machine, nom: &str, genre: &'static str, data: Value) {
    if let Value::Object(data) = data {
        machine.deposer(Contenu::Propriete { nom: nom.into(), lue: Lue { genre, data } });
    }
}
