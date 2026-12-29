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
mod boissons;
mod depot;
mod device;
mod etat;
mod grains;
mod machine;
mod parc;
mod reglages;
mod statistiques;
mod systeme;

use std::net::{IpAddr, SocketAddr};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use boissons::Envoi;
pub use coffeelink_core::ecam;
pub use coffeelink_core::ecam::Generation;
pub use coffeelink_core::grains as protocole_grains;
pub use coffeelink_core::photo;
pub use coffeelink_core::taches::Enfilee;
pub use coffeelink_core::taches::{Attente, DELAI_REPONSE, Genre, Pas, Rang, Tache};
use tokio::sync::watch;

pub use depot::{Contenu, Donnee};
use etat::{EtatMachine, EtatPort};
pub use etat::{Ligne, MonitorDate, ReponseBrute, RequeteOta, Sens, Vue, VueMachine};
pub use grains::Balayage;
pub use machine::ConfigMachine;
use machine::Machine;
pub use parc::{Faible, Sonde};
pub use statistiques::Releve;
pub use systeme::{Fiche, Journaux, PointLocal, Presence};

/// Durée d'une écoute : au-delà, on cesse de s'annoncer et la machine redevient disponible.
pub const DUREE_ECOUTE: Duration = Duration::from_secs(5 * 60);
/// Une demande est de toute façon menée à son terme ; ceci laisse voir la suite, sans tenir la machine
/// plus que nécessaire : elle n'a qu'un interlocuteur, et chaque annonce la sollicite.
const DUREE_COMMANDE: Duration = Duration::from_secs(3 * 60);
const DUREE_LECTURE: Duration = Duration::from_secs(30);

/// Ce qui est commun à toutes les machines.
#[derive(Debug, Clone)]
pub struct Config {
    /// Adresse que nous annonçons : elle doit être joignable **depuis les machines**.
    pub serveur_ip: Option<String>,
    /// Port d'écoute réservé aux machines, annoncé avec l'adresse.
    pub port: u16,
    /// Adresse supplémentaire admise sur ce port, quand un NAT masque celle des machines.
    pub machine_source: Option<IpAddr>,
    /// Autorise les tâches qui agissent sur une machine ; sinon elles sont refusées avant la file.
    pub commandes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refus {
    /// Jamais un repli vers une autre machine : ce serait agir sur la mauvaise.
    #[error("machine « {0} » inconnue : recharger la page, ou en choisir une autre")]
    MachineInconnue(String),
    #[error("{0}")]
    Impossible(String),
}

/// Une trame ECAM telle que la machine l'attend : suivie de l'heure, en base64.
pub fn dater(trame: &[u8]) -> String {
    ecam::valeur_datapoint(trame, secondes())
}

#[derive(Clone)]
pub struct Runtime(Arc<Interne>);

struct Interne {
    config: Config,
    /// Change à chaud, par [`Runtime::synchroniser`] seulement.
    machines: RwLock<Vec<Arc<Machine>>>,
    depot: Sender<Donnee>,
    port: Mutex<EtatPort>,
    /// Prévient les abonnés qu'une nouvelle [`Vue`] est disponible.
    version: watch::Sender<u64>,
    /// Adresse du port une fois ouvert.
    ecoute: tokio::sync::Mutex<Option<SocketAddr>>,
}

impl Runtime {
    /// La première machine est celle par défaut. Ce qui est lu sur les machines part dans `depot`.
    pub fn new(config: Config, machines: impl IntoIterator<Item = ConfigMachine>, depot: &Sender<Donnee>) -> Self {
        let version = watch::Sender::new(0);
        Self(Arc::new(Interne {
            config,
            machines: RwLock::new(
                machines.into_iter().map(|c| Arc::new(Machine::new(c, version.clone(), depot.clone()))).collect(),
            ),
            depot: depot.clone(),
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

    pub fn port_ouvert(&self) -> bool {
        self.port().port != 0
    }

    /// S'annonce à une machine et demande son état pendant [`DUREE_ECOUTE`].
    ///
    /// # Errors
    ///
    /// Le réglage manquant ou le port fermé, plutôt qu'un faux succès : s'annoncer sans port ouvert
    /// évincerait l'interlocuteur actuel de la machine sans pouvoir le remplacer.
    pub fn ecouter(&self, id: Option<&str>) -> Result<(), Refus> {
        self.ecouter_pour(id, DUREE_ECOUTE, |_| Ok(()))
    }

    /// Fait accepter un travail par la machine, puis l'écoute le temps de le mener.
    fn ecouter_pour<T>(
        &self,
        id: Option<&str>,
        duree: Duration,
        travail: impl FnOnce(&mut EtatMachine) -> Result<T, Refus>,
    ) -> Result<T, Refus> {
        let machine = self.machine(id)?;
        if let Some(probleme) = self.probleme(&machine) {
            return Err(Refus::Impossible(probleme));
        }
        let (accepte, lancer) = machine.modifier(|e| {
            // Vérifié sous le verrou : ce qui entrerait dans une file abandonnée ne partirait jamais.
            if machine.est_retiree() {
                return Err(Refus::Impossible("la machine vient d'être modifiée : recommencer".into()));
            }
            let accepte = travail(e)?;
            // Une écoute plus longue, déjà demandée, n'est pas raccourcie.
            e.ecoute_jusqua = e.ecoute_jusqua.max(Some(Instant::now() + duree));
            Ok((accepte, !std::mem::replace(&mut e.annonce_en_cours, true)))
        })?;
        if lancer {
            tokio::spawn(annonce::boucle(self.clone(), machine));
        }
        Ok(accepte)
    }

    /// Met une tâche en file et écoute la machine le temps de la mener. Seul chemin vers une machine.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::ecouter`], si la file est pleine, ou si la tâche agit sur la machine alors
    /// que [`Config::commandes`] ne l'autorise pas.
    pub fn demander(&self, id: Option<&str>, tache: Tache) -> Result<Enfilee, Refus> {
        self.machine(id)?;
        if tache.genre() == Genre::Commande && !self.0.config.commandes {
            return Err(Refus::Impossible(
                "commandes désactivées : ce serveur est en lecture seule (COFFEELINK_COMMANDES)".into(),
            ));
        }
        let libelle = tache.libelle().to_owned();
        let duree = if tache.genre() == Genre::Commande { DUREE_COMMANDE } else { DUREE_LECTURE };
        self.ecouter_pour(id, duree, |e| {
            let enfilee = e.file.enfiler(tache, millis()).map_err(|pleine| Refus::Impossible(pleine.to_string()))?;
            let suite = if enfilee.fusionnee { "déjà demandée" } else { "demandée" };
            e.noter(Sens::Systeme, "tâche", format!("{} « {libelle} » {suite}", enfilee.id));
            Ok(enfilee)
        })
    }

    /// Cesse de s'annoncer, et abandonne ce qui était demandé, sauf un arrêt : il est mené à son terme.
    ///
    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn arreter_ecoute(&self, id: Option<&str>) -> Result<(), Refus> {
        self.machine(id)?.modifier(|e| {
            e.ecoute_jusqua = None;
            e.file.annuler_sauf_arret("écoute arrêtée", millis());
        });
        Ok(())
    }

    /// De quoi rendre compte d'un enregistrement : compté s'il a réussi, dit dans le journal sinon.
    ///
    /// Ne retient pas le runtime : celui qui enregistre s'arrête quand il disparaît.
    pub fn temoin(&self) -> impl Fn(&str, Result<(), String>) + Send + 'static {
        let runtime = self.faible();
        move |id, resultat| {
            if let Some(runtime) = runtime.reprendre()
                && let Ok(machine) = runtime.machine(Some(id))
            {
                machine.modifier(|e| match resultat {
                    Ok(()) => e.enregistrements += 1,
                    Err(erreur) => e.noter(Sens::Systeme, "base", format!("donnée non enregistrée : {erreur}")),
                });
            }
        }
    }

    /// Prévient les interfaces que des données de cette machine ont changé en base.
    pub fn signaler_enregistrement(&self, id: &str) {
        if let Ok(machine) = self.machine(Some(id)) {
            machine.modifier(|e| e.enregistrements += 1);
        }
    }

    /// L'identifiant de la machine désignée, ou de celle par défaut.
    ///
    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn identifiant(&self, id: Option<&str>) -> Result<String, Refus> {
        Ok(self.machine(id)?.config.id.clone())
    }

    pub fn vue(&self) -> Vue {
        let machines = self.machines().iter().map(|m| m.vue(self.probleme(m))).collect();
        let port = self.port();
        Vue {
            maintenant: millis(),
            port: port.port,
            journal: port.journal.lignes(),
            machines,
            commandes: self.0.config.commandes,
        }
    }

    /// Ajoute au journal du serveur une ligne qui ne concerne aucune machine. Jamais de secret ici.
    pub fn noter_serveur(&self, sujet: &'static str, resume: impl Into<String>) {
        self.modifier_port(|p| p.journal.noter(Sens::Systeme, sujet, resume));
    }

    pub fn abonner(&self) -> watch::Receiver<u64> {
        self.0.version.subscribe()
    }

    /// Nombre d'abonnés en cours, pour que l'appelant puisse le borner.
    pub fn abonnes(&self) -> usize {
        self.0.version.receiver_count()
    }

    /// La machine désignée, ou celle par défaut si aucune ne l'est.
    fn machine(&self, id: Option<&str>) -> Result<Arc<Machine>, Refus> {
        let machines = self.0.machines.read().unwrap_or_else(PoisonError::into_inner);
        let trouvee = match id {
            Some(id) => machines.iter().find(|m| m.config.id == id),
            None => machines.first(),
        };
        trouvee.cloned().ok_or_else(|| Refus::MachineInconnue(id.unwrap_or_default().into()))
    }

    fn machines(&self) -> Vec<Arc<Machine>> {
        self.0.machines.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Ce qui ne va pas dans l'adresse que nous annonçons, pour une machine jointe sur ce port.
    fn probleme_annonce(&self, port_machine: u16) -> Option<String> {
        let Some(ip) = self.0.config.serveur_ip.as_deref() else {
            return Some("COFFEELINK_SERVER_IP n'est pas définie : c'est l'adresse que la machine doit joindre".into());
        };
        let locale = ip.eq_ignore_ascii_case("localhost")
            || ip.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
        // Une machine simulée sur la boucle locale est le seul cas où cette adresse a un sens.
        (locale && port_machine == 80)
            .then(|| format!("COFFEELINK_SERVER_IP vaut {ip} : la machine se connecterait à elle-même"))
    }

    /// Ce qui empêche d'établir la liaison, s'il y a quelque chose.
    fn probleme(&self, machine: &Machine) -> Option<String> {
        self.probleme_annonce(machine.config.port).or_else(|| machine.probleme()).or_else(|| {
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
        self.machines().into_iter().filter(|m| nat || m.est_a(pair)).collect()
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

fn secondes() -> u32 {
    u32::try_from(maintenant().as_secs()).unwrap_or(u32::MAX)
}

fn millis() -> u64 {
    u64::try_from(maintenant().as_millis()).unwrap_or(u64::MAX)
}
