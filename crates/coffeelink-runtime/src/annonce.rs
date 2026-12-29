//! Ce que nous disons à la machine : `local_reg`, et la lecture de son DSN.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use coffeelink_core::taches::Evenement;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Bytes;
use hyper::header::{CONNECTION, CONTENT_TYPE, HOST};
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use tokio::net::{TcpStream, lookup_host};
use tokio::time::{MissedTickBehavior, interval, timeout};

use crate::depot::Contenu;
use crate::etat::EtatMachine;
use crate::machine::Machine;
use crate::parc::Sonde;
use crate::{Runtime, Sens, millis};

const PERIODE: Duration = Duration::from_millis(2500);
/// Une machine qui refuse ou ne répond pas est sollicitée de moins en moins : jusqu'à un tour sur
/// quatre (10 s) quand quelque chose l'attend, sur douze (30 s) sinon.
const TOURS_PASSES_MAX: u32 = 3;
const TOURS_PASSES_SANS_DEMANDE: u32 = 11;
/// Au repos et sans rien à lui demander, un tour sur quatre suffit (10 s). Chaque annonce lui fait
/// rouvrir une session, et son module Wi-Fi est modeste.
const TOURS_AU_CALME: u32 = 4;
/// Au-delà, l'état connu ne dit plus si elle est au repos.
const ETAT_FIABLE: u64 = 90_000;
const REPONSE_MAX: usize = 64 * 1024;

pub(crate) type Erreur = Box<dyn std::error::Error + Send + Sync>;

/// S'annonce tant que l'écoute est active. Une seule boucle tourne à la fois par machine ; elle
/// s'arrête d'elle-même quand la machine est retirée, qui n'a alors plus ni écoute ni demande.
pub(crate) async fn boucle(rt: Runtime, machine: Arc<Machine>) {
    machine.modifier(|e| e.noter(Sens::Systeme, "écoute", "démarrée"));
    if machine.etat().dsn.is_none() {
        lire_dsn(&machine).await;
    }
    let mut battement = interval(PERIODE);
    // Après une annonce lente, ne pas rattraper les tours manqués en rafale.
    battement.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let (mut echecs, mut a_passer, mut calmes) = (0, 0, 0);
    let (mut contact, mut rien_a_faire) = (None, true);
    loop {
        battement.tick().await;
        let (finie, urgence, calme, vide, vue) = machine.modifier(|e| {
            avancer(e);
            let finie = !e.ecoute_active();
            if finie {
                e.ecoute_jusqua = None;
                e.annonce_en_cours = false;
                e.noter(Sens::Systeme, "écoute", "terminée");
            }
            (finie, e.file.urgence(), au_calme(e, millis()), e.file.est_vide(), e.dernier_contact)
        });
        if finie {
            return;
        }
        // Elle est venue, même si notre annonce a semblé échouer ; ou une demande vient d'arriver.
        if vue != contact || (rien_a_faire && !vide) {
            (echecs, a_passer) = (0, 0);
        }
        (contact, rien_a_faire) = (vue, vide);
        // Une demande remet aussitôt au rythme plein.
        calmes = if calme { calmes + 1 } else { 0 };
        if calmes % TOURS_AU_CALME != 0 {
            continue;
        }
        if a_passer > 0 && !urgence {
            a_passer -= 1;
            continue;
        }
        echecs = if annoncer(&rt, &machine).await { 0 } else { echecs + 1 };
        a_passer = u32::saturating_sub(echecs, 1).min(if vide { TOURS_PASSES_SANS_DEMANDE } else { TOURS_PASSES_MAX });
    }
}

/// Rien à lui demander, et un état récent qui la dit au repos.
fn au_calme(e: &EtatMachine, maintenant: u64) -> bool {
    let repos = e
        .monitor
        .as_ref()
        .is_some_and(|m| m.monitor.au_repos != Some(false) && maintenant.saturating_sub(m.at) <= ETAT_FIABLE);
    repos && e.file.est_vide()
}

/// Le temps ne passe pas tout seul dans la file : une machine qui ne vient jamais n'y changerait rien.
fn avancer(e: &mut EtatMachine) {
    // Relevé sur une ECAM réelle : en veille, elle rend ses propriétés mais ignore les trames.
    let veille = e.monitor.as_ref().is_some_and(|m| m.monitor.state_byte == 0x04);
    for evenement in e.file.tic(millis()) {
        let resume = match evenement {
            Evenement::Muette { id, libelle, restantes } => {
                let autres = if restantes > 0 { format!(", et {restantes} autre(s) avec elle") } else { String::new() };
                let cause = if e.annonce_acceptee {
                    "la machine accepte nos annonces mais n'arrive pas jusqu'ici : un pare-feu ?"
                } else {
                    "la machine ne vient pas"
                };
                format!("{id} « {libelle} » abandonnée{autres} : {cause}")
            }
            Evenement::Repris { id, pas } => format!("{id} · « {pas} » sans réponse, remis en fin de tâche"),
            Evenement::Perdu { id, pas } => format!("{id} · « {pas} » sans réponse après reprise : abandonné"),
            Evenement::Finie { id, libelle, motif: None, .. } => format!("{id} « {libelle} » terminée"),
            Evenement::Finie { id, libelle, motif: Some(motif), .. } => {
                let indice = if veille && motif.contains("sans réponse") { " (machine en veille ?)" } else { "" };
                format!("{id} « {libelle} » : {motif}{indice}")
            }
        };
        e.noter(Sens::Systeme, "tâche", resume);
    }
}

/// Vrai si la machine a accepté l'annonce.
async fn annoncer(rt: &Runtime, machine: &Machine) -> bool {
    let port = rt.port().port;
    let corps = json!({ "local_reg": {
        "ip": rt.0.config.serveur_ip, "port": port, "uri": "/local_lan", "notify": 1,
    }});
    let resultat = requete(machine, Method::POST, "/local_reg.json", Some(corps.to_string()), 8).await;
    let acceptee = matches!(resultat, Ok((statut, _)) if statut < 300);
    {
        let mut e = machine.etat();
        e.annonce_acceptee = acceptee;
        if acceptee {
            e.derniere_annonce = Some(millis());
        }
        if resultat.is_ok() {
            e.file.signe(millis());
        }
    }
    let resume = match resultat {
        // La machine répond 202 ; l'absence d'erreur ne se journalise pas toutes les 2,5 s.
        Ok((statut, _)) if statut < 300 => return true,
        Ok((statut, _)) => format!("la machine répond, mais refuse la liaison : HTTP {statut}"),
        Err(e) => format!("machine injoignable : {e}"),
    };
    machine.modifier(|e| e.noter(Sens::Sortant, "local_reg", resume));
    false
}

async fn lire_dsn(machine: &Machine) {
    let sonde = sonder(machine).await;
    machine.modifier(|e| match sonde.dsn {
        Some(dsn) => {
            e.noter(Sens::Entrant, "DSN", "lu sur la machine");
            machine.deposer(Contenu::Dsn(dsn.clone()));
            e.dsn = Some(dsn);
        }
        None => {
            let motif = sonde.erreur.unwrap_or_else(|| "réponse sans host_symname".into());
            e.noter(Sens::Entrant, "DSN", format!("inconnu : {motif}"));
        }
    });
}

pub(crate) async fn sonder(machine: &Machine) -> Sonde {
    let hote = machine.config.ip.clone();
    match requete(machine, Method::GET, "/regtoken.json", None, 4).await {
        Ok((statut, corps)) => {
            let json: Value = serde_json::from_slice(&corps).unwrap_or_default();
            let dsn = json["host_symname"].as_str().filter(|dsn| dsn_valide(dsn)).map(str::to_owned);
            Sonde { hote, statut: Some(statut), dsn, erreur: None }
        }
        Err(erreur) => Sonde { hote, statut: None, dsn: None, erreur: Some(erreur.to_string()) },
    }
}

/// N'importe quel serveur peut répondre à cette adresse, et ce numéro entre ensuite dans une URL.
fn dsn_valide(dsn: &str) -> bool {
    dsn.len() >= 6 && dsn.bytes().all(|o| o.is_ascii_alphanumeric() || o == b'-')
}

/// La machine n'écoute qu'en IPv4, et refuse un en-tête `Host` qui ne soit pas son adresse.
async fn resoudre(hote: &str, port: u16) -> Result<SocketAddr, Erreur> {
    if let Ok(ip) = hote.parse::<IpAddr>() {
        return Ok((ip, port).into());
    }
    let adresses = lookup_host((hote, port)).await;
    let ipv4 = adresses.map_err(|e| format!("nom d'hôte « {hote} » non résolu ({e})"))?.find(SocketAddr::is_ipv4);
    ipv4.ok_or_else(|| format!("nom d'hôte « {hote} » sans adresse IPv4").into())
}

/// Une requête HTTP directe : ni proxy système, ni redirection, en-têtes dans la casse habituelle.
pub(crate) async fn requete(
    machine: &Machine,
    methode: Method,
    chemin: &str,
    corps: Option<String>,
    secondes: u64,
) -> Result<(u16, Bytes), Erreur> {
    let config = &machine.config;
    let hote = config.ip.as_deref().ok_or("adresse de la machine non configurée")?;
    timeout(Duration::from_secs(secondes), async {
        let adresse = resoudre(hote, config.port).await?;
        let flux = TcpStream::connect(adresse).await?;
        machine.etat().adresse = Some(adresse.ip());
        let (mut envoi, connexion) = hyper::client::conn::http1::Builder::new()
            .title_case_headers(true)
            .handshake::<_, Full<Bytes>>(TokioIo::new(flux))
            .await?;
        tokio::spawn(connexion);
        let mut requete = Request::builder()
            .method(methode)
            .uri(chemin)
            .header(HOST, adresse.ip().to_string())
            .header(CONNECTION, "close");
        if corps.is_some() {
            requete = requete.header(CONTENT_TYPE, "application/json");
        }
        let reponse = envoi.send_request(requete.body(Full::from(corps.unwrap_or_default()))?).await?;
        let statut = reponse.status().as_u16();
        let corps = Limited::new(reponse.into_body(), REPONSE_MAX).collect().await?.to_bytes();
        Ok((statut, corps))
    })
    .await
    .map_err(|_| "délai dépassé")?
}
