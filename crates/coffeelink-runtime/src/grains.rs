//! Les demandes et les réponses qui concernent les profils de grains.

use coffeelink_core::ecam::{self, Generation};
use coffeelink_core::grains::{self, Emplacement, Reglages};
use coffeelink_core::taches::{Attente, DELAI_PROPRIETE, DELAI_REPONSE, Enfilee, Genre, Pas, Rang, Tache, VueFile};
use serde::Serialize;

use crate::depot::Contenu;
use crate::etat::EtatMachine;
use crate::machine::Machine;
use crate::{Refus, Runtime, Sens, dater, millis};

/// Présence à tenir après une commande : rien ne revient pour dire qu'elle est appliquée.
const FENETRE: u64 = 20_000;
const BALAYAGE: &str = "Balayage des grains ";

/// Un balayage en cours ou en attente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Balayage {
    #[serde(rename = "from")]
    pub premier: u8,
    #[serde(rename = "next")]
    pub suivant: u8,
    #[serde(rename = "to")]
    pub dernier: u8,
}

impl Balayage {
    /// Déduit de la file, seule à savoir où en est la machine.
    pub fn de(file: &VueFile) -> Option<Self> {
        file.encours.iter().chain(&file.attente).find_map(|t| {
            let (premier, dernier) = t.label.strip_prefix(BALAYAGE)?.split_once('–')?;
            let (premier, dernier) = (premier.parse().ok()?, dernier.parse().ok()?);
            let suivant = u8::try_from(t.faits).ok().and_then(|n| n.checked_add(premier)).unwrap_or(dernier);
            Some(Self { premier, suivant: suivant.min(dernier), dernier })
        })
    }
}

fn lecture(index: u8) -> Pas {
    let trame = dater(&grains::demande(index));
    Pas::new(format!("Profil {index}"), Attente::Reponse { trame, commande: grains::LECTURE }, DELAI_REPONSE)
}

fn synchro() -> Pas {
    Pas::new(grains::PROPRIETE_SYNC, Attente::Propriete, DELAI_PROPRIETE)
}

fn commande(libelle: String, trame: &[u8]) -> Tache {
    let pas = Pas::new(libelle.clone(), Attente::Fenetre { trame: dater(trame) }, FENETRE);
    Tache::new(libelle, Rang::Commande, Genre::Commande, vec![pas])
}

impl Runtime {
    /// Lit les profils `premier` à `dernier`, puis le profil actif et les mesures de la machine.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_grains(&self, id: Option<&str>, premier: u8, dernier: u8) -> Result<Enfilee, Refus> {
        let pas = (premier..=dernier).map(lecture).chain([synchro()]).collect();
        let tache = Tache::new(format!("{BALAYAGE}{premier}–{dernier}"), Rang::Lecture, Genre::Lecture, pas);
        self.demander(id, tache.avec_cle(format!("beans:{premier}-{dernier}")))
    }

    /// Lit un seul profil.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_grain(&self, id: Option<&str>, index: u8) -> Result<Enfilee, Refus> {
        let tache =
            Tache::new(format!("Lecture du profil {index}"), Rang::Lecture, Genre::Lecture, vec![lecture(index)]);
        self.demander(id, tache.avec_cle(format!("bean:{index}")))
    }

    /// Rend un profil actif sur la machine.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn choisir_grain(&self, id: Option<&str>, emplacement: Emplacement) -> Result<Enfilee, Refus> {
        // La même machine pour la commande et sa vérification, même si celle par défaut change.
        let machine = self.identifiant(id)?;
        let id = Some(machine.as_str());
        let index = emplacement.index();
        let enfilee =
            self.demander(id, commande(format!("Choix du profil {index}"), &grains::selection(emplacement)))?;
        self.verifier(id, index);
        Ok(enfilee)
    }

    /// Écrit un profil dans la machine, ou le supprime si `visible` est faux. Persistant.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`], ou si la machine est une Striker, qui code autrement la mouture.
    pub fn ecrire_grain(
        &self,
        id: Option<&str>,
        emplacement: Emplacement,
        nom: &str,
        reglages: Reglages,
        visible: bool,
    ) -> Result<Enfilee, Refus> {
        let machine = self.machine(id)?;
        if machine.etat().generation == Generation::Striker {
            return Err(Refus::Impossible("écriture d'un profil non prise en charge sur une machine Striker".into()));
        }
        let id = Some(machine.config.id.as_str());
        let index = emplacement.index();
        let geste = if visible { "Écriture" } else { "Suppression" };
        let trame = grains::ecriture(emplacement, nom, reglages, visible);
        let enfilee = self.demander(id, commande(format!("{geste} du profil {index}"), &trame))?;
        self.verifier(id, index);
        Ok(enfilee)
    }

    /// Le nombre d'espressos à tirer avant que l'écoulement mesuré dise quelque chose de la mouture.
    ///
    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn seuil_affinage(&self, id: Option<&str>) -> Result<u32, Refus> {
        let generation = self.machine(id)?.etat().generation;
        Ok(match generation {
            Generation::Classic => 5,
            Generation::Striker => 3,
        })
    }

    /// Relit après une commande : elle ne rend pas de réponse. Si la file est pleine, tant pis — la
    /// commande, elle, est acceptée.
    fn verifier(&self, id: Option<&str>, index: u8) {
        let pas = vec![lecture(index), synchro()];
        let tache = Tache::new(format!("Vérification du profil {index}"), Rang::Lecture, Genre::Lecture, pas);
        let _ = self.demander(id, tache.avec_cle(format!("bean-verif:{index}")));
    }
}

/// Traite une propriété si elle parle de grains ; rend faux sinon.
pub(crate) fn recevoir(machine: &Machine, e: &mut EtatMachine, nom: &str, valeur: &str) -> bool {
    let resume = if valeur.is_empty() {
        return false;
    } else if nom == grains::PROPRIETE_SYNC {
        grains::decoder_synchro(valeur).map(|synchro| {
            let resume = format!("profil actif {}", synchro.choisi);
            machine.deposer(Contenu::SynchroGrains(synchro));
            resume
        })
    } else if ecam::commande(valeur) == Some(grains::LECTURE) {
        grains::decoder(valeur).map(|profil| {
            // La réponse arrive par une propriété, alors que le pas attend une commande.
            e.file.reponse_recue(grains::LECTURE, millis());
            let resume = format!("profil {} lu", profil.index);
            machine.deposer(Contenu::Grain { propriete: nom.to_owned(), profil });
            resume
        })
    } else {
        return false;
    };
    // Même illisible, la propriété est arrivée : la redemander rendrait les mêmes octets.
    e.file.propriete_recue(nom, millis());
    e.noter(Sens::Entrant, "grains", resume.unwrap_or_else(|erreur| format!("{nom} refusée ({erreur})")));
    true
}
