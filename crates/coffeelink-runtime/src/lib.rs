//! Liaison avec les machines, indépendante du framework web.
//!
//! En LAN mode les rôles sont inversés : nous **annonçons** notre adresse à la machine
//! (`local_reg`), et c'est elle qui vient chercher ses commandes et pousser son état.
//!
//! Un seul port d'écoute sert toutes les machines ; chacune a sa session, son verrou et son journal.
//!
//! ⚠️ Une machine ne retient qu'**un** interlocuteur local. S'annoncer évince l'application
//! officielle ou un autre serveur : c'est donc un acte explicite et borné dans le temps
//! ([`Runtime::ecouter`]), jamais un effet de bord du démarrage.

mod annonce;
mod device;
mod etat;
mod machine;

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use coffeelink_core::ecam::Generation;
use tokio::sync::watch;

use etat::EtatPort;
pub use etat::{Ligne, MonitorDate, Sens, Vue, VueMachine};
pub use machine::ConfigMachine;
use machine::Machine;

/// Durée d'une écoute : au-delà, on cesse de s'annoncer et la machine redevient disponible.
pub const DUREE_ECOUTE: Duration = Duration::from_secs(5 * 60);

/// Ce qui est commun à toutes les machines.
#[derive(Debug, Clone)]
pub struct Config {
    /// Adresse que nous annonçons : elle doit être joignable **depuis les machines**.
    pub serveur_ip: Option<String>,
    /// Port d'écoute réservé aux machines, annoncé avec l'adresse.
    pub port: u16,
    /// Adresse supplémentaire admise sur ce port, quand un NAT masque celle des machines.
    pub machine_source: Option<IpAddr>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    /// Jamais un repli vers une autre machine : ce serait agir sur la mauvaise.
    #[error("machine « {0} » inconnue : recharger la page, ou en choisir une autre")]
    MachineInconnue(String),
    #[error("{0}")]
    Impossible(String),
}

#[derive(Clone)]
pub struct Runtime(Arc<Interne>);

struct Interne {
    config: Config,
    machines: Vec<Arc<Machine>>,
    port: Mutex<EtatPort>,
    /// Prévient les abonnés qu'une nouvelle [`Vue`] est disponible.
    version: watch::Sender<u64>,
    /// Adresse du port une fois ouvert.
    ecoute: tokio::sync::Mutex<Option<SocketAddr>>,
}

impl Runtime {
    /// La première machine est celle par défaut.
    pub fn new(config: Config, machines: impl IntoIterator<Item = ConfigMachine>) -> Self {
        let version = watch::Sender::new(0);
        Self(Arc::new(Interne {
            config,
            machines: machines.into_iter().map(|c| Arc::new(Machine::new(c, version.clone()))).collect(),
            port: Mutex::default(),
            version,
            ecoute: tokio::sync::Mutex::new(None),
        }))
    }

    /// Ouvre le port des machines. Sans effet s'il l'est déjà.
    pub async fn demarrer(&self) -> std::io::Result<SocketAddr> {
        let mut ecoute = self.0.ecoute.lock().await;
        if let Some(adresse) = *ecoute {
            return Ok(adresse);
        }
        let adresse = match device::ouvrir(self.clone()).await {
            Ok(adresse) => adresse,
            Err(erreur) => {
                self.signaler_port_ferme(&erreur);
                return Err(erreur);
            }
        };
        *ecoute = Some(adresse);
        drop(ecoute);
        self.modifier_port(|p| {
            p.port = adresse.port();
            p.erreur = None;
            p.journal.noter(Sens::Systeme, "serveur", format!("port machine {} ouvert", adresse.port()));
        });
        Ok(adresse)
    }

    /// S'annonce à une machine et demande son état pendant [`DUREE_ECOUTE`].
    ///
    /// # Errors
    ///
    /// Le réglage manquant ou le port fermé, plutôt qu'un faux succès : s'annoncer sans port ouvert
    /// évincerait l'interlocuteur actuel de la machine sans pouvoir le remplacer.
    pub fn ecouter(&self, id: Option<&str>) -> Result<(), Refus> {
        let machine = self.machine(id)?;
        if let Some(probleme) = self.probleme(machine) {
            return Err(Refus::Impossible(probleme));
        }
        let lancer = machine.modifier(|e| {
            e.ecoute_jusqua = Some(Instant::now() + DUREE_ECOUTE);
            !std::mem::replace(&mut e.annonce_en_cours, true)
        });
        if lancer {
            tokio::spawn(annonce::boucle(self.clone(), Arc::clone(machine)));
        }
        Ok(())
    }

    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn arreter_ecoute(&self, id: Option<&str>) -> Result<(), Refus> {
        self.machine(id)?.modifier(|e| e.ecoute_jusqua = None);
        Ok(())
    }

    pub fn vue(&self) -> Vue {
        let machines = self.0.machines.iter().map(|m| m.vue(self.probleme(m))).collect();
        let port = self.port();
        Vue { maintenant: millis(), port: port.port, journal: port.journal.lignes(), machines }
    }

    pub fn abonner(&self) -> watch::Receiver<u64> {
        self.0.version.subscribe()
    }

    /// Nombre d'abonnés en cours, pour que l'appelant puisse le borner.
    pub fn abonnes(&self) -> usize {
        self.0.version.receiver_count()
    }

    /// La machine désignée, ou celle par défaut si aucune ne l'est.
    fn machine(&self, id: Option<&str>) -> Result<&Arc<Machine>, Refus> {
        let trouvee = match id {
            Some(id) => self.0.machines.iter().find(|m| m.config.id == id),
            None => self.0.machines.first(),
        };
        trouvee.ok_or_else(|| Refus::MachineInconnue(id.unwrap_or_default().into()))
    }

    /// Ce qui empêche d'établir la liaison, s'il y a quelque chose.
    fn probleme(&self, machine: &Machine) -> Option<String> {
        let Some(ip) = self.0.config.serveur_ip.as_deref() else {
            return Some("COFFEELINK_SERVER_IP n'est pas définie : c'est l'adresse que la machine doit joindre".into());
        };
        let locale = ip.eq_ignore_ascii_case("localhost")
            || ip.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
        // Une machine simulée sur la boucle locale est le seul cas où cette adresse a un sens.
        if locale && machine.config.port == 80 {
            return Some(format!("COFFEELINK_SERVER_IP vaut {ip} : la machine se connecterait à elle-même"));
        }
        machine.probleme().or_else(|| {
            let port = self.port();
            (port.port == 0).then(|| {
                port.erreur.clone().unwrap_or_else(|| "le port réservé à la machine n'est pas encore ouvert".into())
            })
        })
    }

    /// L'ouverture est retentée régulièrement : seule une cause nouvelle est notée.
    fn signaler_port_ferme(&self, erreur: &std::io::Error) {
        let port = self.0.config.port;
        let cause = if erreur.kind() == std::io::ErrorKind::AddrInUse {
            format!("le port {port}, réservé à la machine, est déjà pris : le serveur Node.js tourne-t-il encore ?")
        } else {
            format!("le port {port}, réservé à la machine, ne s'ouvre pas : {erreur}")
        };
        if self.port().erreur.as_ref() == Some(&cause) {
            return;
        }
        self.modifier_port(|p| {
            p.journal.noter(Sens::Systeme, "serveur", cause.clone());
            p.erreur = Some(cause);
        });
    }

    /// Les machines qui peuvent se trouver à cette adresse. Aucune : c'est un tiers.
    ///
    /// Un autre appareil du réseau, même sans la clé, pourrait sinon remplacer une session ou
    /// décaler son flux chiffré. Plusieurs : un NAT les confond, l'échange de clés tranchera.
    fn machines_a(&self, pair: IpAddr) -> Vec<Arc<Machine>> {
        let pair = pair.to_canonical();
        let nat = self.0.config.machine_source.is_some_and(|ip| ip.to_canonical() == pair);
        self.0.machines.iter().filter(|m| nat || m.est_a(pair)).cloned().collect()
    }

    fn port(&self) -> MutexGuard<'_, EtatPort> {
        self.0.port.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn modifier_port(&self, f: impl FnOnce(&mut EtatPort)) {
        f(&mut self.port());
        self.0.version.send_modify(|v| *v += 1);
    }
}

fn maintenant() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default()
}

fn millis() -> u64 {
    u64::try_from(maintenant().as_millis()).unwrap_or(u64::MAX)
}
