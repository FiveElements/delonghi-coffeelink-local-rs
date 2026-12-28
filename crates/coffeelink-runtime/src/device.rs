//! Le port des machines : `/local_lan/*` et la trace des demandes OTA.
//!
//! Le client HTTP de l'ESP32 est rudimentaire et enchaîne ses requêtes sur une même connexion :
//! réponses à `Content-Length` explicite, jamais de fragmentation, connexion maintenue.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use coffeelink_core::ecam;
use coffeelink_core::monitor;
use coffeelink_core::session::{Echange, Enveloppe, Role, SessionLan};
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::{Body as _, Bytes, Incoming};
use hyper::header::{CONNECTION, CONTENT_TYPE, HeaderValue};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::etat::{EtatMachine, MonitorDate};
use crate::machine::Machine;
use crate::{Runtime, Sens, maintenant, millis};

const CORPS_MAX: usize = 64 * 1024;
const CONNEXIONS_MAX: usize = 32;
/// Une connexion muette plus longtemps est fermée.
const INACTIVITE: Duration = Duration::from_secs(75);
/// Une connexion qui n'envoie rien dès l'ouverture est fermée bien plus tôt.
const PREMIERE_REQUETE: Duration = Duration::from_secs(10);
/// Un intrus insistant ne doit pas chasser le reste du journal.
const PERIODE_REFUS: Duration = Duration::from_secs(10);

type Reponse = Response<Full<Bytes>>;

/// Une connexion admise, et la machine qui s'y trouve.
struct Connexion {
    pair: SocketAddr,
    /// Jamais vide.
    candidates: Vec<Arc<Machine>>,
    /// Désignée par son échange de clés, quand l'adresse n'a pas suffi.
    designee: Mutex<Option<Arc<Machine>>>,
}

impl Connexion {
    /// `None` tant qu'on ne sait pas laquelle parle : elle devra rouvrir une session.
    fn machine(&self) -> Option<Arc<Machine>> {
        match self.candidates.as_slice() {
            [seule] => Some(Arc::clone(seule)),
            _ => self.designee.lock().unwrap_or_else(PoisonError::into_inner).clone(),
        }
    }

    fn designer(&self, machine: &Arc<Machine>) {
        *self.designee.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(machine));
    }

    /// Note dans le journal de la machine, ou dans celui du port si on ne sait pas laquelle c'est.
    fn noter(&self, rt: &Runtime, sujet: &'static str, resume: String) {
        match self.machine() {
            Some(machine) => machine.modifier(|e| e.noter(Sens::Entrant, sujet, resume)),
            None => rt.modifier_port(|p| p.journal.noter(Sens::Entrant, sujet, resume)),
        }
    }
}

pub(crate) async fn ouvrir(rt: Runtime) -> std::io::Result<SocketAddr> {
    let ecouteur = TcpListener::bind(("0.0.0.0", rt.0.config.port)).await?;
    let adresse = ecouteur.local_addr()?;
    let places = Arc::new(Semaphore::new(CONNEXIONS_MAX));
    tokio::spawn(async move {
        let mut dernier_refus: Option<Instant> = None;
        loop {
            let (flux, pair) = match ecouteur.accept().await {
                Ok(connexion) => connexion,
                Err(erreur) => {
                    tracing::warn!(%erreur, "port machine : connexion refusée");
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            };
            // Écartés avant de prendre une place : un tiers ne peut donc pas toutes les occuper.
            let candidates = rt.machines_a(pair.ip());
            let place = if candidates.is_empty() {
                Err("ce n'est pas une machine connue")
            } else {
                Arc::clone(&places).try_acquire_owned().map_err(|_| "trop de connexions")
            };
            let place = match place {
                Ok(place) => place,
                Err(motif) => {
                    if dernier_refus.is_none_or(|t| t.elapsed() > PERIODE_REFUS) {
                        dernier_refus = Some(Instant::now());
                        rt.modifier_port(|p| {
                            let resume = format!("refusée depuis {} : {motif}", pair.ip());
                            p.journal.noter(Sens::Entrant, "connexion", resume);
                        });
                    }
                    continue;
                }
            };
            let _ = flux.set_nodelay(true);
            let rt = rt.clone();
            let connexion = Arc::new(Connexion { pair, candidates, designee: Mutex::new(None) });
            tokio::spawn(async move {
                let service = service_fn(move |requete| {
                    let (rt, connexion) = (rt.clone(), Arc::clone(&connexion));
                    async move { Ok::<_, Infallible>(repondre(&rt, &connexion, requete).await) }
                });
                if !matches!(timeout(PREMIERE_REQUETE, flux.readable()).await, Ok(Ok(()))) {
                    return;
                }
                let resultat = http1::Builder::new()
                    .title_case_headers(true)
                    .timer(TokioTimer::new())
                    .header_read_timeout(INACTIVITE)
                    .serve_connection(TokioIo::new(flux), service)
                    .await;
                if let Err(erreur) = resultat {
                    // Une requête que hyper refuse n'atteint jamais `repondre` : c'est ici, et
                    // seulement ici, qu'on verrait l'ESP32 parler un HTTP qu'il n'accepte pas.
                    tracing::warn!(%pair, %erreur, "port machine : connexion interrompue");
                }
                drop(place);
            });
        }
    });
    Ok(adresse)
}

async fn repondre(rt: &Runtime, connexion: &Connexion, requete: Request<Incoming>) -> Reponse {
    let (tete, corps) = requete.into_parts();
    let chemin = tete.uri.path();

    if chemin.starts_with("/ota_status.json") || chemin.starts_with("/local_lan/lan_ota") {
        let resume: String = format!("{} {chemin}", tete.method).chars().take(200).collect();
        connexion.noter(rt, "OTA", resume);
        return json_brut(StatusCode::NOT_FOUND, r#"{"ota":"none"}"#);
    }
    if !chemin.starts_with("/local_lan/") {
        return json_brut(StatusCode::NOT_FOUND, "{}");
    }

    // Une taille annoncée trop grande est refusée d'emblée, sans attendre le corps.
    if corps.size_hint().lower() > CORPS_MAX as u64 {
        return corps_refuse();
    }
    let lecture = timeout(INACTIVITE, Limited::new(corps, CORPS_MAX).collect()).await;
    let Ok(Ok(corps)) = lecture else { return corps_refuse() };
    let corps = corps.to_bytes();

    match (&tete.method, chemin) {
        (&Method::POST, "/local_lan/key_exchange.json") => echange_de_cles(rt, connexion, &corps),
        (&Method::GET, "/local_lan/commands.json") => commande(connexion),
        (&Method::POST, c) if c.contains("/property/datapoint") => datapoint(connexion, &corps),
        _ => json_brut(StatusCode::OK, "{}"),
    }
}

fn corps_refuse() -> Reponse {
    let mut reponse = json_brut(StatusCode::PAYLOAD_TOO_LARGE, r#"{"error":"corps refusé"}"#);
    reponse.headers_mut().insert(CONNECTION, HeaderValue::from_static("close"));
    reponse
}

fn json_brut(statut: StatusCode, corps: impl Into<Bytes>) -> Reponse {
    let mut reponse = Response::new(Full::new(corps.into()));
    *reponse.status_mut() = statut;
    reponse.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    reponse
}

#[derive(Deserialize)]
struct CorpsEchange<'a> {
    #[serde(borrow)]
    key_exchange: DemandeEchange<'a>,
}

#[derive(Deserialize)]
struct DemandeEchange<'a> {
    random_1: String,
    /// Gardé tel qu'écrit : ces caractères entrent dans la dérivation des clés.
    #[serde(borrow)]
    time_1: &'a RawValue,
    #[serde(default)]
    key_id: Value,
    #[serde(default)]
    proto: Value,
    #[serde(default)]
    ver: Value,
}

fn echange_de_cles(rt: &Runtime, connexion: &Connexion, corps: &[u8]) -> Reponse {
    let Ok(CorpsEchange { key_exchange: demande }) = serde_json::from_slice(corps) else {
        return json_brut(StatusCode::BAD_REQUEST, r#"{"error":"key_exchange illisible"}"#);
    };
    if demande.proto != 1 || demande.ver != 1 {
        return json_brut(StatusCode::UPGRADE_REQUIRED, r#"{"error":"ver"}"#);
    }
    let adresse = connexion.pair.ip();
    let cle_id = demande.key_id.as_u64().or_else(|| demande.key_id.as_str()?.parse().ok());
    let mut connues = connexion
        .candidates
        .iter()
        .filter(|m| cle_id.is_some() && m.config.cle_lan_id == cle_id && !m.config.cle_lan.is_empty());
    // Deux machines de même numéro derrière un NAT : refuser plutôt que deviner.
    let (Some(machine), None) = (connues.next(), connues.next()) else {
        connexion.noter(rt, "session", format!("refusée : key_id inattendu ({adresse})"));
        return json_brut(StatusCode::PRECONDITION_FAILED, r#"{"error":"keyid"}"#);
    };
    let Ok(random2) = alea(16) else {
        return json_brut(StatusCode::INTERNAL_SERVER_ERROR, r#"{"error":"alea"}"#);
    };
    let time2 = millis();
    let session = SessionLan::new(
        &Echange {
            cle_lan: machine.config.cle_lan.as_bytes(),
            random1: &demande.random_1,
            random2: &random2,
            time1: demande.time_1.get().trim_matches('"'),
            time2: &time2.to_string(),
        },
        Role::Client,
    );
    connexion.designer(machine);
    machine.modifier(|e| {
        let etat = if e.session.is_some() { "rouverte" } else { "établie" };
        e.noter(Sens::Entrant, "session", format!("{etat} avec {adresse}"));
        e.session = Some(session);
        // Une session neuve recommence par `device_connected`.
        e.visites = 0;
        e.session_depuis = Some(time2);
        e.dernier_contact = Some(time2);
    });
    json_brut(StatusCode::OK, format!(r#"{{"random_2":"{random2}","time_2":{time2}}}"#))
}

/// Une visite, une commande. En dehors d'une écoute, la machine repart sans rien.
fn commande(connexion: &Connexion) -> Reponse {
    let reponse = connexion.machine().and_then(|machine| {
        machine.modifier(|e| {
            let demande = machine.config.generation.propriete_demande();
            let (charge, resume) = prochaine_commande(e, demande);
            let session = e.session.as_mut()?;
            let corps = session.encapsuler(&charge);
            e.dernier_contact = Some(millis());
            if let Some(resume) = resume {
                e.noter(Sens::Sortant, "commande", resume);
            }
            Some(corps)
        })
    });
    match reponse {
        Some(corps) => json_brut(StatusCode::OK, corps),
        None => json_brut(StatusCode::PRECONDITION_FAILED, "no session"),
    }
}

fn prochaine_commande(e: &mut EtatMachine, demande: &str) -> (String, Option<&'static str>) {
    if e.session.is_none() {
        return ("{}".into(), None);
    }
    if !e.ecoute_active() {
        e.visites = 0;
        return ("{}".into(), None);
    }
    let visite = e.visites;
    e.visites += 1;
    let secondes = u32::try_from(maintenant().as_secs()).unwrap_or(u32::MAX);
    // Sans `device_connected` en tête puis régulièrement, la machine nous croit partis.
    if visite.is_multiple_of(5) {
        return (propriete(e, "device_connected", &secondes.to_string(), None), Some("présence"));
    }
    let valeur = ecam::valeur_datapoint(&ecam::demande_monitor(), secondes);
    let id = format!("{:08x}", e.visites);
    (propriete(e, demande, &valeur, Some(&id)), Some("demande de l'état (0x75)"))
}

fn propriete(e: &EtatMachine, nom: &str, valeur: &str, id: Option<&str>) -> String {
    let mut p = json!({
        "base_type": "string", "dsn": e.dsn.as_deref().unwrap_or_default(),
        "name": nom, "value": valeur, "metadata": {},
    });
    if let Some(id) = id {
        p["id"] = id.into();
    }
    json!({ "properties": [{ "property": p }] }).to_string()
}

fn datapoint(connexion: &Connexion, corps: &[u8]) -> Reponse {
    let accuse = connexion.machine().and_then(|machine| {
        machine.modifier(|e| {
            let session = e.session.as_mut()?;
            let clair = serde_json::from_slice::<Enveloppe>(corps)
                .map_err(|_| "corps illisible".to_owned())
                .and_then(|enveloppe| session.decapsuler(&enveloppe).map_err(|r| r.to_string()));
            let accuse = session.encapsuler("{}");
            match clair {
                Ok(clair) => {
                    e.dernier_contact = Some(millis());
                    let mut lues = Vec::new();
                    match serde_json::from_str(&clair) {
                        Ok(json) => collecter(&json, &mut lues),
                        Err(_) => e.noter(Sens::Entrant, "session", "datapoint authentique mais illisible (tronqué ?)"),
                    }
                    for (nom, valeur) in lues {
                        recevoir(e, &nom, &valeur);
                    }
                }
                Err(motif) => e.noter(Sens::Entrant, "session", format!("datapoint refusé : {motif}")),
            }
            Some(accuse)
        })
    });
    json_brut(StatusCode::OK, accuse.unwrap_or_else(|| "{}".into()))
}

/// Toutes les paires `name` / `value`, à n'importe quelle profondeur.
fn collecter(v: &Value, sortie: &mut Vec<(String, String)>) {
    match v {
        Value::Array(elements) => elements.iter().for_each(|x| collecter(x, sortie)),
        Value::Object(champs) => {
            if let (Some(Value::String(nom)), Some(Value::String(valeur))) = (champs.get("name"), champs.get("value")) {
                sortie.push((nom.clone(), valeur.clone()));
            }
            champs.values().for_each(|x| collecter(x, sortie));
        }
        _ => {}
    }
}

fn recevoir(e: &mut EtatMachine, nom: &str, valeur: &str) {
    if !ecam::est_monitor(nom) {
        // Le nom seul : une valeur peut porter un numéro de série ou un nom saisi par l'utilisateur.
        e.noter(Sens::Entrant, "propriété", format!("{nom} (non décodée par ce prototype)"));
        return;
    }
    match monitor::decoder(valeur) {
        Ok(monitor) => {
            e.noter(Sens::Entrant, "état", monitor.raw.clone());
            e.monitor = Some(MonitorDate { at: millis(), monitor });
        }
        Err(erreur) => e.noter(Sens::Entrant, "état", format!("décodage impossible ({erreur})")),
    }
}

/// Aléa alphanumérique sans biais : le protocole transporte ces valeurs en texte.
fn alea(longueur: usize) -> Result<String, getrandom::Error> {
    const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut texte = String::with_capacity(longueur);
    let mut octets = [0; 32];
    while texte.len() < longueur {
        getrandom::fill(&mut octets)?;
        // 248 = 4 × 62 : au-delà, le modulo favoriserait les premiers caractères.
        let retenus = octets.iter().filter(|&&o| o < 248).map(|&o| char::from(ALPHABET[usize::from(o) % 62]));
        texte.extend(retenus.take(longueur - texte.len()));
    }
    Ok(texte)
}
