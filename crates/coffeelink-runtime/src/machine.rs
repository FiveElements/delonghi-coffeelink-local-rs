//! Une machine : ses réglages, et son état derrière son propre verrou.

use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use coffeelink_core::ecam::Generation;
use tokio::sync::watch;

use crate::depot::{Contenu, Donnee};
use crate::etat::{EtatMachine, VueMachine};
use crate::{Sens, millis};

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

/// Ce qui désigne un appareil et permet de lui parler.
///
/// Ne change jamais : à une autre adresse, ou avec une autre clé, c'est une autre [`Machine`], qui
/// n'hérite ni de la session ni des demandes. Pas de `Debug` : elle porte la clé LAN.
#[derive(PartialEq, Eq)]
pub(crate) struct Liaison {
    pub id: String,
    pub ip: Option<String>,
    pub port: u16,
    pub cle_lan: String,
    pub cle_lan_id: Option<u64>,
}

pub(crate) struct Machine {
    pub config: Liaison,
    etat: Mutex<EtatMachine>,
    /// Ne s'écrit que sous le verrou de l'état.
    retiree: AtomicBool,
    version: watch::Sender<u64>,
    depot: Sender<Donnee>,
}

impl Machine {
    pub fn new(config: ConfigMachine, version: watch::Sender<u64>, depot: Sender<Donnee>) -> Self {
        Self::avec(config, EtatMachine::default(), version, depot)
    }

    fn avec(c: ConfigMachine, etat: EtatMachine, version: watch::Sender<u64>, depot: Sender<Donnee>) -> Self {
        let etat = EtatMachine { label: c.label, dsn: c.dsn, generation: c.generation, ..etat };
        let config = Liaison { id: c.id, ip: c.ip, port: c.port, cle_lan: c.cle_lan, cle_lan_id: c.cle_lan_id };
        Self { config, etat: Mutex::new(etat), retiree: AtomicBool::new(false), version, depot }
    }

    /// La même liaison, au nom, au numéro de série et à la génération près.
    pub fn convient(&self, c: &ConfigMachine) -> bool {
        let m = &self.config;
        (&m.id, &m.ip, m.port, &m.cle_lan, m.cle_lan_id) == (&c.id, &c.ip, c.port, &c.cle_lan, c.cle_lan_id)
    }

    /// Reprend ce qui peut changer sans toucher à la liaison.
    pub fn actualiser(&self, c: ConfigMachine) {
        {
            let e = self.etat();
            if (&e.label, &e.dsn, e.generation) == (&c.label, &c.dsn, c.generation) {
                return;
            }
        }
        self.modifier(|e| {
            (e.label, e.dsn) = (c.label, c.dsn);
            if e.generation != c.generation {
                e.generation = c.generation;
                // Une écriture se code autrement d'une génération à l'autre.
                let annulees = e.file.annuler_commandes("génération de la machine corrigée", millis());
                let resume = format!("génération {:?} ; {annulees} commande(s) annulée(s)", c.generation);
                e.noter(Sens::Systeme, "modèle", resume);
            }
        });
    }

    /// Celle qui prend la place de celle-ci sous le même identifiant. Seule l'histoire est reprise.
    pub fn remplacer(&self, config: ConfigMachine) -> Self {
        self.retirer("adresse ou clé modifiée");
        let etat = self.modifier(|e| EtatMachine {
            file: std::mem::take(&mut e.file),
            journal: std::mem::take(&mut e.journal),
            // Une version : ce qui a été lu avant est à relire.
            enregistrements: e.enregistrements + 1,
            ..EtatMachine::default()
        });
        Self::avec(config, etat, self.version.clone(), self.depot.clone())
    }

    /// Plus rien ne partira vers cet appareil, et plus rien n'en sera retenu.
    pub fn retirer(&self, motif: &str) {
        self.modifier(|e| {
            self.retiree.store(true, Ordering::Release);
            let annulees = e.file.annuler(None, motif, millis());
            e.session = None;
            e.ecoute_jusqua = None;
            e.noter(Sens::Systeme, "machine", format!("{motif} ; {annulees} demande(s) annulée(s)"));
        });
    }

    pub fn est_retiree(&self) -> bool {
        self.retiree.load(Ordering::Acquire)
    }

    pub fn deposer(&self, contenu: Contenu) {
        // Une réponse tardive de l'ancien appareil passerait pour celle du nouveau.
        if self.est_retiree() {
            return;
        }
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
            Some("adresse de la machine inconnue : la renseigner sur la page Machines, ou définir MACHINE_IP".into())
        } else if c.cle_lan.is_empty() {
            Some("clé LAN inconnue : la récupérer sur la page Machines, ou définir LANIP_KEY et LANIP_KEY_ID".into())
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
            label: e.label.clone(),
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
