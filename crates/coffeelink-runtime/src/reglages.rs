//! Les écritures persistantes dans une machine, et ses réglages.

use coffeelink_core::ecam::{self, Generation, MODES_MONITOR};
use coffeelink_core::reglages::{self, Ordre, REGLAGES, reglage};
use coffeelink_core::taches::{Attente, DELAI_REPONSE, Enfilee, Genre, Pas, Rang, Tache};
use serde::Serialize;

use crate::depot::Contenu;
use crate::etat::EtatMachine;
use crate::machine::Machine;
use crate::{Refus, Runtime, Sens, dater, millis};

/// Présence à tenir après une écriture : la machine ne l'accuse pas.
const FENETRE: u64 = 20_000;
/// Au début du libellé de tout ce qui lit ou écrit un réglage.
const REGLAGE: &str = "Réglage";

/// Une réponse de la machine, telle quelle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReponseBrute {
    pub at: u64,
    pub hex: String,
}

impl Runtime {
    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn generation(&self, id: Option<&str>) -> Result<Generation, Refus> {
        Ok(self.machine(id)?.etat().generation)
    }

    /// Écrit dans la machine, pour de bon : chaque trame part une seule fois, dans l'ordre donné.
    ///
    /// Une tâche et non plusieurs : un geste à moitié fait doit se voir.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn ecrire(&self, id: Option<&str>, libelle: &str, etapes: &[(&str, &[u8])]) -> Result<Enfilee, Refus> {
        let pas = etapes.iter().map(|(nom, trame)| Pas::new(*nom, Attente::Fenetre { trame: dater(trame) }, FENETRE));
        self.demander(id, Tache::new(libelle, Rang::Commande, Genre::Commande, pas.collect()))
    }

    /// Écrit un réglage, puis demande à le relire : c'est la seule façon de savoir s'il a été retenu.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn ecrire_reglage(&self, id: Option<&str>, ordre: &Ordre) -> Result<Enfilee, Refus> {
        let libelle = format!("{REGLAGE} {}", ordre.libelle());
        let enfilee = self.ecrire(id, &libelle, &[(&libelle, &ordre.trame())])?;
        // File pleine : l'écriture, elle, est acceptée, et la page dit que rien n'a été relu.
        let _ = self.relire_reglage(id, ordre.adresse());
        Ok(enfilee)
    }

    fn relire_reglage(&self, id: Option<&str>, adresse: u16) -> Result<(), Refus> {
        let generation = self.generation(id)?;
        let Some(r) = reglage(adresse) else { return Ok(()) };
        let libelle = format!("{REGLAGE}s · relecture de « {} »", r.nom);
        match r.propriete(generation) {
            Some(propriete) => self.lire_proprietes(id, &libelle, &[propriete.to_owned()]),
            None => self.lire_adresses(id, &libelle, adresse, 1),
        }
        .map(drop)
    }

    /// Demande tous les réglages. L'heure de démarrage n'a pas de propriété : elle se lit par trame, et
    /// seulement si `heure`, car un modèle qui n'en a pas n'y répondrait jamais.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_reglages(&self, id: Option<&str>, heure: bool) -> Result<Vec<Enfilee>, Refus> {
        let generation = self.generation(id)?;
        let proprietes: Vec<_> = REGLAGES.iter().filter_map(|r| r.propriete(generation)).map(str::to_owned).collect();
        let mut taches = vec![self.lire_proprietes(id, &format!("{REGLAGE}s de la machine"), &proprietes)?];
        if heure {
            taches.push(self.lire_adresses(id, &format!("{REGLAGE}s · heure de démarrage"), 64, 2)?);
        }
        Ok(taches)
    }

    fn lire_adresses(&self, id: Option<&str>, libelle: &str, premiere: u16, nombre: u8) -> Result<Enfilee, Refus> {
        let trame = dater(&reglages::demande(premiere, nombre));
        let pas = Pas::new(libelle, Attente::Reponse { trame, commande: reglages::LECTURE }, DELAI_REPONSE);
        let tache = Tache::new(libelle, Rang::Lecture, Genre::Lecture, vec![pas]);
        self.demander(id, tache.avec_cle(format!("reglages:{premiere}+{nombre}")))
    }

    /// Vrai si un réglage est en train d'être écrit ou relu : la valeur connue peut être dépassée.
    ///
    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn reglages_en_cours(&self, id: Option<&str>) -> Result<bool, Refus> {
        let file = self.machine(id)?.etat().file.vue();
        Ok(file.encours.iter().chain(&file.attente).any(|t| t.label.starts_with(REGLAGE)))
    }

    /// Demande l'état sous l'une de ses trois formes. Pour le diagnostic : rien n'est décodé des deux
    /// premières, que l'application officielle n'emploie pas par Wi-Fi.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn demander_mode(&self, id: Option<&str>, mode: usize) -> Result<(Vec<u8>, Enfilee), Refus> {
        let commande = *MODES_MONITOR.get(mode).ok_or_else(|| Refus::Impossible("mode inconnu".into()))?;
        let trame = ecam::demande_mode(commande);
        let libelle = format!("État, mode {mode} (0x{commande:02x})");
        let pas = Pas::new(libelle.clone(), Attente::Reponse { trame: dater(&trame), commande }, DELAI_REPONSE);
        let tache = Tache::new(libelle, Rang::Lecture, Genre::Lecture, vec![pas]);
        Ok((trame.to_vec(), self.demander(id, tache.avec_cle(format!("monitormode:{mode}")))?))
    }

    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn derniere_reponse(&self, id: Option<&str>) -> Result<Option<ReponseBrute>, Refus> {
        let lue = self.machine(id)?.etat().derniere_reponse.clone();
        Ok(lue.map(|(at, hex)| ReponseBrute { at, hex }))
    }
}

/// Traite une valeur si elle porte des réglages ; rend faux sinon.
pub(crate) fn recevoir(machine: &Machine, e: &mut EtatMachine, nom: &str, valeur: &str) -> bool {
    if !reglages::est_reponse(valeur) {
        return false;
    }
    let propriete = (nom != "data_response").then(|| nom.to_owned());
    // Même illisible, c'est bien ce qu'on attendait : la redemander rendrait les mêmes octets.
    match &propriete {
        Some(nom) => e.file.propriete_recue(nom, millis()),
        None => e.file.reponse_recue(reglages::LECTURE, millis()),
    };
    let resume = match reglages::decoder(valeur) {
        Ok(releve) => {
            let resume = releve.iter().map(|(adresse, v)| format!("{adresse} = {v}")).collect::<Vec<_>>().join(", ");
            machine.deposer(Contenu::Reglages { propriete, releve, hex: ecam::brut(valeur).unwrap_or_default() });
            resume
        }
        Err(erreur) => format!("{nom} refusée ({erreur})"),
    };
    e.noter(Sens::Entrant, "réglages", resume);
    true
}
