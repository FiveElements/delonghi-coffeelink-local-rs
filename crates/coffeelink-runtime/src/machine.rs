//! Une machine : ses réglages, et son état derrière son propre verrou.

use std::net::IpAddr;
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use coffeelink_core::ecam::Generation;
use tokio::sync::watch;

use crate::depot::{Contenu, Donnee};
use crate::etat::{EtatMachine, VueMachine};
use crate::millis;

/// Pas de `Debug` : elle porte la clé LAN.
#[derive(Clone)]
pub struct ConfigMachine {
    /// `m1`, `m2`… : celui de la base, stable et jamais réattribué.
    pub id: String,
    pub label: Option<String>,
    pub ip: Option<String>,
    /// Toujours 80 sur une vraie machine.
    pub port: u16,
    pub dsn: Option<String>,
    /// Chaîne base64 telle quelle : elle n'est jamais décodée.
    pub cle_lan: String,
    pub cle_lan_id: Option<u64>,
    pub generation: Generation,
}

pub(crate) struct Machine {
    pub config: ConfigMachine,
    etat: Mutex<EtatMachine>,
    version: watch::Sender<u64>,
    depot: Sender<Donnee>,
}

impl Machine {
    pub fn new(config: ConfigMachine, version: watch::Sender<u64>, depot: Sender<Donnee>) -> Self {
        let etat = EtatMachine { dsn: config.dsn.clone(), ..EtatMachine::default() };
        Self { config, etat: Mutex::new(etat), version, depot }
    }

    pub fn deposer(&self, contenu: Contenu) {
        let donnee = Donnee { machine: self.config.id.clone(), at: millis(), contenu };
        if self.depot.send(donnee).is_err() {
            tracing::error!(machine = self.config.id, "donnée perdue : plus personne ne l'enregistre");
        }
    }

    pub fn etat(&self) -> MutexGuard<'_, EtatMachine> {
        self.etat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn modifier<T>(&self, f: impl FnOnce(&mut EtatMachine) -> T) -> T {
        let resultat = f(&mut self.etat());
        self.version.send_modify(|v| *v += 1);
        resultat
    }

    /// Ce qui manque à cette machine pour établir la liaison.
    pub fn probleme(&self) -> Option<String> {
        let c = &self.config;
        if c.ip.is_none() {
            Some(
                "adresse de la machine inconnue : définir MACHINE_IP, ou reprendre la base de la version Node.js"
                    .into(),
            )
        } else if c.cle_lan.is_empty() {
            Some(
                "clé LAN inconnue : définir LANIP_KEY et LANIP_KEY_ID, ou reprendre la base de la version Node.js"
                    .into(),
            )
        } else if c.cle_lan_id.is_none() {
            Some("numéro de clé LAN inconnu : définir LANIP_KEY_ID, qui accompagne LANIP_KEY".into())
        } else {
            None
        }
    }

    pub fn est_a(&self, pair: IpAddr) -> bool {
        let configuree = self.config.ip.as_deref().and_then(|ip| ip.parse::<IpAddr>().ok());
        // Un nom d'hôte n'a d'adresse connue qu'une fois la machine jointe.
        configuree.or_else(|| self.etat().adresse).is_some_and(|ip| ip.to_canonical() == pair)
    }

    pub fn vue(&self, probleme: Option<String>) -> VueMachine {
        let e = self.etat();
        let restant = e.ecoute_jusqua.and_then(|fin| fin.checked_duration_since(Instant::now()));
        VueMachine {
            id: self.config.id.clone(),
            label: self.config.label.clone(),
            probleme,
            dsn: e.dsn.clone(),
            ecoute_jusqua: restant.map(|r| millis() + u64::try_from(r.as_millis()).unwrap_or(0)),
            session_depuis: e.session_depuis,
            dernier_contact: e.dernier_contact,
            monitor: e.monitor.clone(),
            file: e.file.vue(),
            enregistrements: e.enregistrements,
            journal: e.journal.lignes(),
        }
    }
}
