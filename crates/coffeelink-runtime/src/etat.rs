//! L'état du port et des machines, et ce qu'on en montre.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use coffeelink_core::ecam::Generation;
use coffeelink_core::monitor::Monitor;
use coffeelink_core::session::SessionLan;
use coffeelink_core::taches::{File, VueFile};
use serde::Serialize;

use crate::millis;

/// Lignes gardées dans chaque journal ; au-delà, les plus anciennes sont oubliées.
pub const JOURNAL_MAX: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Sens {
    Entrant,
    Sortant,
    Systeme,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ligne {
    /// Unique entre tous les journaux.
    pub id: u64,
    pub at: u64,
    pub sens: Sens,
    pub sujet: &'static str,
    pub resume: String,
    pub repetitions: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorDate {
    pub at: u64,
    #[serde(flatten)]
    pub monitor: Monitor,
}

/// Photographie du serveur. Ne contient jamais de clé LAN.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vue {
    /// L'heure de ce serveur, en millisecondes Unix : celle du navigateur peut différer.
    pub maintenant: u64,
    /// Port réservé aux machines ; 0 tant qu'il n'est pas ouvert.
    pub port: u16,
    /// Ce qui ne concerne aucune machine en particulier, du plus récent au plus ancien.
    pub journal: Vec<Ligne>,
    /// La première est celle par défaut.
    pub machines: Vec<VueMachine>,
    /// Faux : le serveur refuse tout ce qui agirait sur une machine.
    pub commandes: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VueMachine {
    pub id: String,
    pub label: Option<String>,
    /// Réglage manquant ou port fermé, qui empêche la liaison.
    pub probleme: Option<String>,
    pub dsn: Option<String>,
    /// Fin de l'écoute en cours, en millisecondes Unix.
    pub ecoute_jusqua: Option<u64>,
    /// Ouverture de la session LAN, en millisecondes Unix.
    pub session_depuis: Option<u64>,
    pub dernier_contact: Option<u64>,
    pub monitor: Option<MonitorDate>,
    /// Ce qui est demandé à la machine, en cours, en attente et terminé.
    pub file: VueFile,
    /// Change à chaque donnée enregistrée : relire alors ce qui vient de la base.
    pub enregistrements: u64,
    /// Du plus récent au plus ancien.
    pub journal: Vec<Ligne>,
}

#[derive(Default)]
pub(crate) struct Journal(VecDeque<Ligne>);

impl Journal {
    /// Ajoute une ligne, ou compte une répétition si la dernière dit la même chose.
    pub fn noter(&mut self, sens: Sens, sujet: &'static str, resume: impl Into<String>) {
        static PROCHAIN_ID: AtomicU64 = AtomicU64::new(1);
        let resume = resume.into();
        tracing::info!(?sens, sujet, "{resume}");
        if let Some(tete) = self.0.front_mut()
            && (tete.sens, tete.sujet, &tete.resume) == (sens, sujet, &resume)
        {
            tete.repetitions += 1;
            tete.at = millis();
            return;
        }
        let id = PROCHAIN_ID.fetch_add(1, Ordering::Relaxed);
        self.0.push_front(Ligne { id, at: millis(), sens, sujet, resume, repetitions: 1 });
        self.0.truncate(JOURNAL_MAX);
    }

    pub fn lignes(&self) -> Vec<Ligne> {
        self.0.iter().cloned().collect()
    }
}

#[derive(Default)]
pub(crate) struct EtatPort {
    /// 0 tant que le port n'est pas ouvert.
    pub port: u16,
    pub erreur: Option<String>,
    pub journal: Journal,
}

#[derive(Default)]
pub(crate) struct EtatMachine {
    /// Adresse à laquelle la machine a répondu, quand elle est configurée par son nom.
    pub adresse: Option<IpAddr>,
    pub label: Option<String>,
    /// Se déduit du modèle, qui n'est connu qu'une fois la machine lue.
    pub generation: Generation,
    pub dsn: Option<String>,
    pub ecoute_jusqua: Option<Instant>,
    pub annonce_en_cours: bool,
    /// La dernière annonce a été acceptée : si la machine ne vient pas, c'est qu'elle ne peut pas.
    pub annonce_acceptee: bool,
    pub session: Option<SessionLan>,
    pub session_depuis: Option<u64>,
    pub dernier_contact: Option<u64>,
    pub visites: u64,
    /// Numéro de la dernière commande envoyée.
    pub commandes: u64,
    pub file: File,
    pub enregistrements: u64,
    pub monitor: Option<MonitorDate>,
    /// La dernière réponse à une commande, telle quelle : sa date et ses octets.
    pub derniere_reponse: Option<(u64, String)>,
    pub journal: Journal,
}

impl EtatMachine {
    /// Une tâche acceptée est menée à son terme, même si les cinq minutes s'achèvent entre-temps.
    pub fn ecoute_active(&self) -> bool {
        self.ecoute_jusqua.is_some_and(|fin| fin > Instant::now()) || !self.file.est_vide()
    }

    pub fn noter(&mut self, sens: Sens, sujet: &'static str, resume: impl Into<String>) {
        self.journal.noter(sens, sujet, resume);
    }
}
