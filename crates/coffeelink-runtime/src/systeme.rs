//! Ce que le serveur sait dire de lui-même et de sa liaison : fiche, présence, journal.

use std::net::IpAddr;

use coffeelink_core::ecam::Generation;
use coffeelink_core::taches::Enfilee;
use hyper::Method;
use serde::Serialize;
use serde_json::Value;

use crate::annonce::requete;
use crate::etat::{MonitorDate, ReponseBrute, RequeteOta, derniere_ligne};
use crate::machine::Machine;
use crate::{Ligne, Refus, Runtime, Sens, millis};

const OTA_GARDEES: usize = 20;
/// Un état plus récent rend une présence automatique inutile.
const ETAT_RECENT: u64 = 30_000;
/// Entre deux présences automatiques : plusieurs onglets ne doivent pas harceler la machine.
const ENTRE_PRESENCES: u64 = 8_000;

/// Les réglages et la liaison d'une machine. Ne contient jamais sa clé LAN.
#[derive(Debug, Clone)]
pub struct Fiche {
    pub id: String,
    pub ip: Option<String>,
    pub generation: &'static str,
    pub propriete_demande: &'static str,
    pub dsn: Option<String>,
    pub cle_lan: bool,
    pub cle_lan_id: Option<u64>,
    pub session: bool,
    pub derniere_annonce: Option<u64>,
    pub monitor: Option<MonitorDate>,
    pub derniere_reponse: Option<ReponseBrute>,
    pub ota: Vec<RequeteOta>,
    pub serveur_ip: Option<String>,
    pub serveur_port: u16,
}

/// La réponse de la machine à `/regtoken.json`, le seul point qu'elle expose sans clé.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PointLocal {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip: Option<IpAddr>,
    pub reachable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regtoken: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub at: u64,
}

/// Ce que devient une demande de présence.
#[derive(Debug, Clone)]
pub enum Presence {
    Demandee(Enfilee),
    /// Rien n'a été demandé, et voici pourquoi.
    Inutile(&'static str, Option<MonitorDate>),
}

/// Les lignes de tous les journaux, de la plus ancienne à la plus récente.
#[derive(Debug, Clone)]
pub struct Journaux {
    /// Avec la machine concernée, s'il y en a une.
    pub lignes: Vec<(Option<String>, Ligne)>,
    /// Vrai : ces lignes remplacent ce que l'appelant avait déjà.
    pub complet: bool,
    pub jusqua: u64,
}

impl Runtime {
    /// # Errors
    ///
    /// Si la machine est inconnue.
    pub fn fiche(&self, id: Option<&str>) -> Result<Fiche, Refus> {
        let machine = self.machine(id)?;
        let (config, e) = (&machine.config, machine.etat());
        Ok(Fiche {
            id: config.id.clone(),
            ip: config.ip.clone(),
            generation: match e.generation {
                Generation::Classic => "classic",
                Generation::Striker => "striker",
            },
            propriete_demande: e.generation.propriete_demande(),
            dsn: e.dsn.clone(),
            cle_lan: !config.cle_lan.is_empty(),
            cle_lan_id: config.cle_lan_id,
            session: e.session.is_some(),
            derniere_annonce: e.derniere_annonce,
            monitor: e.monitor.clone(),
            derniere_reponse: e.derniere_reponse.clone(),
            ota: e.ota.iter().cloned().collect(),
            serveur_ip: self.0.config.serveur_ip.clone(),
            serveur_port: self.0.config.port,
        })
    }

    /// Demande à la machine si elle est là, sans ouvrir de session.
    ///
    /// # Errors
    ///
    /// Si la machine est inconnue. Une machine injoignable se dit dans la [`PointLocal`].
    pub async fn interroger(&self, id: Option<&str>) -> Result<PointLocal, Refus> {
        let machine = self.machine(id)?;
        let resultat = requete(&machine, Method::GET, "/regtoken.json", None, 4).await;
        let base = PointLocal { host: machine.config.ip.clone(), at: millis(), ..PointLocal::default() };
        Ok(match resultat {
            Ok((statut, corps)) => PointLocal {
                ip: machine.etat().adresse,
                reachable: true,
                status: Some(statut),
                regtoken: serde_json::from_slice(&corps).ok().and_then(masquer),
                ..base
            },
            Err(erreur) => PointLocal { error: Some(erreur.to_string()), ..base },
        })
    }

    /// Fait venir l'état de la machine. Sans `force`, s'abstient si c'est inutile ou trop fréquent.
    ///
    /// # Errors
    ///
    /// Comme [`Runtime::demander`].
    pub fn demander_presence(&self, id: Option<&str>, force: bool) -> Result<Presence, Refus> {
        let machine = self.machine(id)?;
        if let Some(probleme) = self.probleme(&machine) {
            return Err(Refus::Impossible(probleme));
        }
        {
            let mut e = machine.etat();
            let maintenant = millis();
            let recent = |at: Option<u64>, delai| at.is_some_and(|at| maintenant.saturating_sub(at) < delai);
            let raison = if force {
                None
            } else if recent(e.monitor.as_ref().map(|m| m.at), ETAT_RECENT) {
                Some("monitor récent")
            } else if !e.file.est_vide() {
                Some("programme en cours")
            } else if recent(e.presence_demandee, ENTRE_PRESENCES) {
                Some("présence déjà demandée récemment")
            } else {
                None
            };
            if let Some(raison) = raison {
                return Ok(Presence::Inutile(raison, e.monitor.clone()));
            }
            e.presence_demandee = Some(maintenant);
        }
        self.lire_etat(id).map(Presence::Demandee)
    }

    /// Le journal après la ligne `depuis`, ou en entier si le rattrapage aurait un trou.
    pub fn journaux(&self, depuis: Option<u64>) -> Journaux {
        // Une ligne ajoutée pendant la lecture attendra la suivante, plutôt que d'en cacher une autre.
        let fin = derniere_ligne();
        let mut evince = 0;
        let mut lignes = Vec::new();
        for machine in self.machines() {
            let e = machine.etat();
            evince = evince.max(e.journal.evince);
            lignes.extend(e.journal.lignes().into_iter().map(|l| (Some(machine.config.id.clone()), l)));
        }
        {
            let port = self.port();
            evince = evince.max(port.journal.evince);
            lignes.extend(port.journal.lignes().into_iter().map(|l| (None, l)));
        }
        let depuis = depuis.filter(|d| *d > 0 && (evince..=fin).contains(d));
        lignes.retain(|(_, l)| l.n <= fin && depuis.is_none_or(|d| l.n > d));
        lignes.sort_by_key(|(_, l)| l.n);
        let jusqua = lignes.last().map_or(fin, |(_, l)| l.n);
        Journaux { lignes, complet: depuis.is_none(), jusqua }
    }

    /// Efface tous les journaux, pour tous les écrans. Rend le nombre de lignes effacées.
    pub fn vider_journaux(&self) -> usize {
        let machines: usize = self.machines().iter().map(|m| m.modifier(|e| e.journal.vider())).sum();
        let mut effacees = 0;
        self.modifier_port(|p| {
            effacees = machines + p.journal.vider();
            if effacees > 0 {
                p.journal.noter(Sens::Systeme, "journal", format!("{effacees} ligne(s) effacée(s) à la demande"));
                // Qui tient encore les lignes effacées doit tout recevoir, pas seulement la suite.
                p.journal.evince = derniere_ligne();
            }
        });
        effacees
    }
}

/// Ce jeton permettrait de rattacher la machine à un autre compte : il ne sort pas d'ici.
fn masquer(reponse: Value) -> Option<Value> {
    let Value::Object(mut champs) = reponse else { return None };
    if let Some(jeton) = champs.get_mut("regtoken").filter(|j| !j.is_null()) {
        *jeton = "masqué".into();
    }
    Some(Value::Object(champs))
}

pub(crate) fn noter_ota(machine: &Machine, methode: &str, url: String, depuis: IpAddr) {
    machine.modifier(|e| {
        e.ota.push_front(RequeteOta { at: millis(), method: methode.to_owned(), url, from: depuis.to_string() });
        e.ota.truncate(OTA_GARDEES);
    });
}
