//! La liste des machines change à chaud : ajout, retrait, autre adresse, autre clé.
//!
//! Une machine dont la liaison change est **remplacée**, jamais modifiée : ce qui tenait encore
//! l'ancienne (connexion, annonce, demande) ne peut donc pas atteindre la nouvelle.

use std::sync::{Arc, PoisonError, Weak};

use crate::machine::{ConfigMachine, Machine};
use crate::{Interne, Refus, Runtime, Sens, annonce};

/// Ce qu'a donné `GET /regtoken.json`, la seule adresse que la machine sert sans session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sonde {
    /// L'adresse interrogée, telle que configurée : elle a pu changer depuis.
    pub hote: Option<String>,
    /// `None` : personne n'a répondu.
    pub statut: Option<u16>,
    /// Le numéro de série ; sans lui, ce qui a répondu n'est pas une machine à café.
    pub dsn: Option<String>,
    pub erreur: Option<String>,
}

/// De quoi retrouver le runtime sans le retenir.
#[derive(Clone)]
pub struct Faible(Weak<Interne>);

impl Faible {
    pub fn reprendre(&self) -> Option<Runtime> {
        self.0.upgrade().map(Runtime)
    }
}

impl Runtime {
    pub fn faible(&self) -> Faible {
        Faible(Arc::downgrade(&self.0))
    }

    /// Fait de `voulues` la liste des machines ; la première devient celle par défaut.
    ///
    /// Une machine inchangée garde sa session et ses demandes, même si son nom ou sa place change.
    /// Une autre adresse ou une autre clé annule tout ce qui était demandé, et arrête l'écoute.
    pub fn synchroniser(&self, voulues: impl IntoIterator<Item = ConfigMachine>) {
        let change = {
            let mut machines = self.0.machines.write().unwrap_or_else(PoisonError::into_inner);
            let mut restantes = machines.clone();
            let mut nouvelles = Vec::new();
            for config in voulues {
                let connue = restantes.iter().position(|m| m.config.id == config.id).map(|i| restantes.remove(i));
                nouvelles.push(match connue {
                    Some(machine) if machine.convient(&config) => {
                        machine.actualiser(config);
                        machine
                    }
                    Some(machine) => Arc::new(machine.remplacer(config)),
                    None => Arc::new(Machine::new(config, self.0.version.clone(), self.0.depot.clone())),
                });
            }
            for machine in &restantes {
                machine.retirer("machine retirée");
            }
            let change = machines.len() != nouvelles.len()
                || machines.iter().zip(&nouvelles).any(|(avant, apres)| !Arc::ptr_eq(avant, apres));
            *machines = nouvelles;
            change
        };
        if change {
            self.0.version.send_modify(|v| *v += 1);
        }
    }

    /// Retire une machine et annule ses demandes. Rend faux si elle n'existait pas.
    pub fn retirer(&self, id: &str) -> bool {
        let retiree = {
            let mut machines = self.0.machines.write().unwrap_or_else(PoisonError::into_inner);
            let place = machines.iter().position(|m| m.config.id == id);
            place.map(|i| machines.remove(i))
        };
        // Annonce aussi la nouvelle liste.
        retiree.map(|m| m.retirer("machine retirée")).is_some()
    }

    /// Demande à l'appareil qui il est. Une lecture directe, qui n'évince personne.
    ///
    /// # Errors
    ///
    /// Si la machine est inconnue ; ne pas la joindre est un résultat, pas une erreur.
    pub async fn sonder(&self, id: &str) -> Result<Sonde, Refus> {
        let machine = self.machine(Some(id))?;
        Ok(annonce::sonder(&machine).await)
    }

    /// Ce qui empêcherait toute machine de nous joindre.
    pub fn probleme_serveur(&self) -> Option<String> {
        let machines = self.machines();
        let port = machines.iter().map(|m| m.config.port).find(|&p| p != 80).unwrap_or(80);
        self.probleme_annonce(port)
    }

    /// Ajoute une ligne au journal d'une machine. Jamais une clé, un mot de passe ni un jeton.
    pub fn noter(&self, id: &str, sujet: &'static str, resume: impl Into<String>) {
        if let Ok(machine) = self.machine(Some(id)) {
            machine.modifier(|e| e.noter(Sens::Systeme, sujet, resume));
        }
    }
}
