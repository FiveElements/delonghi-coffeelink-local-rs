//! Ce qu'on demande à une machine à propos de ses boissons.

use std::time::Duration;

use coffeelink_core::boisson::{self, Action, Mode, Reglage};
use coffeelink_core::ecam;
use coffeelink_core::taches::{Attente, DELAI_PROPRIETE, Enfilee, Genre, Pas, Rang, Tache};

use crate::{Refus, Runtime, dater, millis};

/// Présence tenue après une trame qui agit : la machine n'y répond rien.
const PRESENCE: Duration = Duration::from_secs(75);
/// Le temps laissé à la machine pour se dire au repos : elle ne donne son état que toutes les 13 s.
const PRESENCE_ARRET: Duration = Duration::from_secs(30);
const PRESENCE_VEILLE: Duration = Duration::from_secs(20);
const PRESENCE_PROFIL: Duration = Duration::from_secs(10);
/// Plus qu'une lecture ordinaire, pour la même raison.
const DELAI_ETAT: u64 = 15_000;

/// Une commande acceptée, et la trame qui partira.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envoi {
    pub trame: Vec<u8>,
    pub enfilee: Enfilee,
}

impl Runtime {
    /// Fait couler une boisson, une seule fois, et refuse la suivante tant qu'elle n'a pas fini. Les réglages doivent avoir été vérifiés.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`], ou si les réglages ne tiennent pas dans une trame.
    pub fn preparer(
        &self,
        id: Option<&str>,
        nom: &str,
        boisson: u8,
        profil: u8,
        action: Action,
        reglages: &[Reglage],
    ) -> Result<Envoi, Refus> {
        let trame = trame(boisson::trame(boisson, profil, Mode::Preparer, action, reglages))?;
        let suite = if action == Action::PreparerInverse { " (lait d'abord)" } else { "" };
        let tache = tache(&format!("Préparer {nom}{suite}"), Rang::Commande, &trame, PRESENCE);
        let tache = tache.qui_prepare(boisson).qui_impose(profil);
        self.envoyer(id, trame, tache)
    }

    /// Arrête la préparation en cours, et annule celles qui ne sont pas encore parties.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`] ; une file pleine n'empêche jamais un arrêt.
    pub fn arreter(&self, id: Option<&str>, boisson: u8, profil: u8) -> Result<Envoi, Refus> {
        let trame = trame(boisson::arreter(boisson, profil))?;
        let tache = tache("Arrêt", Rang::Urgent, &trame, PRESENCE_ARRET).qui_arrete();
        self.envoyer(id, trame, tache)
    }

    /// Allume la machine, ce qui lance un rinçage à l'eau chaude, ou la met en veille.
    ///
    /// Le réveil validé sur une ECAM réelle redit le `profil` actif pendant qu'elle démarre. Inconnu,
    /// il reste tu : le redire au hasard le changerait.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn alimenter(&self, id: Option<&str>, allumer: bool, profil: Option<u8>) -> Result<Envoi, Refus> {
        let (nom, trame, presence) = if allumer {
            ("Allumer", boisson::allumer(), PRESENCE)
        } else {
            ("Éteindre", boisson::eteindre(), PRESENCE_VEILLE)
        };
        let soutien = profil.filter(|_| allumer).map(|p| dater(&boisson::choisir_profil(p)));
        self.envoyer(id, trame.to_vec(), tache(nom, Rang::Commande, &trame, presence).avec_soutien(soutien))
    }

    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn choisir_profil(&self, id: Option<&str>, profil: u8) -> Result<Envoi, Refus> {
        let trame = boisson::choisir_profil(profil);
        // Redemander le même profil ne change rien : ces demandes peuvent se confondre.
        let tache = tache(&format!("Profil {profil}"), Rang::Commande, &trame, PRESENCE_PROFIL)
            .avec_cle(format!("profil:{profil}"))
            .qui_impose(profil)
            .exclusive();
        self.envoyer(id, trame.to_vec(), tache)
    }

    /// Demande des propriétés, une par visite : une lecture, sans effet sur la machine.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_proprietes(&self, id: Option<&str>, libelle: &str, noms: &[String]) -> Result<Enfilee, Refus> {
        let delai = DELAI_PROPRIETE;
        let pas = noms.iter().map(|nom| Pas::new(nom, Attente::Propriete, delai)).collect();
        let mut tries = noms.to_vec();
        tries.sort_unstable();
        let tache = Tache::new(libelle, Rang::Lecture, Genre::Lecture, pas);
        self.demander(id, tache.avec_cle(format!("lecture:{}", tries.join(","))))
    }

    /// Demande l'état de la machine.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn lire_etat(&self, id: Option<&str>) -> Result<Enfilee, Refus> {
        let attente = Attente::Reponse { trame: dater(&ecam::demande_monitor()), commande: ecam::MONITOR };
        let pas = vec![Pas::new("Présence", attente, DELAI_ETAT)];
        self.demander(id, Tache::new("Présence", Rang::Lecture, Genre::Lecture, pas).avec_cle("presence"))
    }

    /// Retire de la file une tâche, ou toutes. Ce qui est déjà parti ne se rattrape qu'avec un arrêt.
    ///
    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn annuler(&self, id: Option<&str>, tache: Option<&str>) -> Result<usize, Refus> {
        Ok(self.machine(id)?.modifier(|e| e.file.annuler(tache, "annulée depuis l'interface", millis())))
    }

    fn envoyer(&self, id: Option<&str>, trame: Vec<u8>, tache: Tache) -> Result<Envoi, Refus> {
        Ok(Envoi { enfilee: self.demander(id, tache)?, trame })
    }
}

fn trame(resultat: Result<Vec<u8>, boisson::Refus>) -> Result<Vec<u8>, Refus> {
    resultat.map_err(|refus| Refus::Impossible(refus.to_string()))
}

/// Une trame qui agit, servie une seule fois si ce n'est pas un arrêt.
fn tache(nom: &str, rang: Rang, trame: &[u8], presence: Duration) -> Tache {
    let delai = u64::try_from(presence.as_millis()).unwrap_or(u64::MAX);
    let pas = Pas::new(nom, Attente::Fenetre { trame: dater(trame) }, delai);
    Tache::new(nom, rang, Genre::Commande, vec![pas])
}
