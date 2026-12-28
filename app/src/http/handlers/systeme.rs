//! La fiche technique, le journal et les lectures de diagnostic. Rien ici n'agit sur la machine.

use coffeelink_core::ecam::hexa;
use coffeelink_core::recettes::SERIE;
use coffeelink_core::sommes::{differences, perimees};
use coffeelink_runtime::{Envoi, Fiche, Journaux, Presence, Runtime, Sens};
use coffeelink_store::{Base, Comptes, Diagnostic, MACHINE_INITIALE, Objet, Propriete};
use laravel::config::Section;
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Map, Value, json};

use super::boissons::rendre;
use super::{Cible, charger, erreur, refuser};
use crate::config::coffeelink::Coffeelink;

/// Relevé figé d'un module, sans donnée propre à un appareil.
const FICHE_APPAREIL: &str = include_str!("../../fiche-appareil.json");
const NOTE_OTA: &str = "En mode LAN, c'est la machine qui vient chercher l'image chez nous : aucune requête reçue signifie qu'aucun OTA n'est distribué par ce serveur.";
const NOTE_RESEAU: &str = "Le mode LAN exige que la machine puisse joindre ce serveur.";
/// Chaque propriété coûte une visite de la machine.
const PROPRIETES_MAX: usize = 64;
const NOM_MAX: usize = 64;

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Systeme", props! { vue => runtime.vue() })
}

/// Ce que la base sait en plus des boissons.
struct Range {
    sommes: Option<Objet>,
    serie: Option<Propriete>,
    proprietes: i64,
    importe: Option<i64>,
    profil: Option<Objet>,
    dsn: bool,
    ota: Value,
    stockage: Diagnostic,
}

impl Range {
    fn charger(base: &Base, machine: &str) -> coffeelink_store::Result<Self> {
        let donnees = base.machine(machine);
        Ok(Self {
            sommes: donnees.meta("checksums")?,
            serie: donnees.propriete(SERIE)?,
            proprietes: donnees.comptes()?.proprietes,
            importe: donnees.meta("importedAt")?,
            profil: donnees.meta("activeProfile")?,
            dsn: donnees.dsn()?.is_some(),
            ota: ota_cloud(donnees.meta("otaCheck")?),
            stockage: base.diagnostic()?,
        })
    }
}

/// Le dernier relevé rangé, jamais une requête : ce serveur ne parle pas au cloud.
fn ota_cloud(dernier: Option<Value>) -> Value {
    json!({ "tokenConfigured": false, "last": dernier })
}

pub async fn show(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    config: Section<Coffeelink>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let machine = cible.machine.as_deref();
    let lu = match charger(&runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let (fiche, sonde) = match (runtime.fiche(machine), runtime.sonder(machine).await) {
        (Ok(fiche), Ok(sonde)) => (fiche, sonde),
        (Err(refus), _) | (_, Err(refus)) => return Ok(refuser(&refus)),
    };
    let id = fiche.id.clone();
    let range = task::spawn_blocking(move || Range::charger(&base, &id)).await??;

    let identification = lu.vue_modele();
    let mut modele = json!(lu.catalogue.modele);
    modele["key"] = lu.catalogue.cle.into();
    modele["nRecipes"] = lu.catalogue.boissons.len().into();
    modele["nBeverages"] = lu.catalogue.boissons.len().into();
    modele["fallback"] = lu.catalogue.repli.into();
    modele["detectedKey"] = identification["key"].clone();
    let champ_du_profil = |cle: &str| range.profil.as_ref().and_then(|p| p.get(cle));
    let (source_dsn, source_cle) = sources(&fiche, &config, range.dsn);
    let serie = range.serie.map(|p| {
        let mut data = p.data;
        data.insert("at".into(), p.at.into());
        data.insert("kind".into(), p.genre.into());
        data
    });

    Ok(Json(json!({
        "deviceSheet": serde_json::from_str::<Value>(FICHE_APPAREIL)?,
        "model": modele,
        "identification": identification,
        "network": {
            "machineIp": fiche.ip, "serverIp": fiche.serveur_ip, "serverPort": fiche.serveur_port,
            "generation": fiche.generation, "dsn": fiche.dsn, "dsnSource": source_dsn, "note": NOTE_RESEAU,
        },
        "local": sonde,
        "protocol": {
            "lanKeyId": fiche.cle_lan_id, "lanKeySet": fiche.cle_lan, "lanKeySource": source_cle,
            "sessionActive": fiche.session, "lastRegisterAt": fiche.derniere_annonce.unwrap_or(0),
            "keepaliveMs": 2500,
            "sendProperty": fiche.propriete_demande, "monitorProperty": "d302_monitor",
            "crypto": "AES-256-CBC en flux persistant, clés dérivées par double HMAC-SHA256",
            "activeProfile": lu.profil_actif(),
            "activeProfileConfirmed": champ_du_profil("confirmed") == Some(&Value::Bool(true)),
        },
        "ota": { "lanRequests": fiche.ota, "lanNote": NOTE_OTA, "cloud": range.ota },
        "storage": stockage(&range.stockage),
        "machineState": {
            "lastMonitor": fiche.monitor, "lastDataResponse": fiche.derniere_reponse,
            "checksums": range.sommes, "serialNumber": serie,
            "propsRead": range.proprietes, "importedAt": range.importe,
        },
    }))
    .into_response())
}

/// D'où viennent le DSN et la clé LAN. L'environnement ne décrit que la première machine.
fn sources(fiche: &Fiche, config: &Coffeelink, dsn_range: bool) -> (&'static str, &'static str) {
    let impose =
        |v: &Option<String>| fiche.id == MACHINE_INITIALE && v.as_deref().is_some_and(|v| !v.trim().is_empty());
    let dsn = match fiche.dsn {
        Some(_) if impose(&config.dsn) => "MACHINE_DSN",
        Some(_) if dsn_range => "cache local",
        Some(_) => "lu sur la machine",
        None => "inconnu",
    };
    let cle = match fiche.cle_lan {
        true if impose(&config.cle_lan) => "LANIP_KEY",
        true => "cache local",
        false => "inconnue",
    };
    (dsn, cle)
}

fn stockage(d: &Diagnostic) -> Value {
    let vue = |c: &Comptes| {
        json!({
            "props": c.proprietes, "stats": c.statistiques, "beanSystems": c.profils,
            "recipes": c.recettes, "beanImages": c.images,
        })
    };
    let total = d.machines.iter().fold(Comptes::default(), |t, (_, c)| Comptes {
        proprietes: t.proprietes + c.proprietes,
        statistiques: t.statistiques + c.statistiques,
        profils: t.profils + c.profils,
        recettes: t.recettes + c.recettes,
        images: t.images + c.images,
    });
    let par_machine: Map<_, _> = d.machines.iter().map(|(id, c)| (id.clone(), vue(c))).collect();
    json!({
        "engine": "sqlite", "file": d.fichier, "schemaVersion": d.schema, "journalMode": d.journal,
        "synchronous": d.synchronous, "sqliteVersion": d.sqlite, "sizeBytes": d.octets,
        "machines": d.machines.len(), "counts": vue(&total), "perMachine": par_machine,
    })
}

/// Le dernier relevé rangé. La vérification auprès du cloud n'est pas portée.
pub async fn ota(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let fiche = match runtime.fiche(cible.machine.as_deref()) {
        Ok(fiche) => fiche,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let id = fiche.id.clone();
    let mut etat = ota_cloud(task::spawn_blocking(move || base.machine(id).meta("otaCheck")).await??);
    etat["dsn"] = fiche.dsn.into();
    etat["lanRequests"] = json!(fiche.ota);
    Ok(Json(etat).into_response())
}

pub async fn sommes(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let id = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id.to_owned(),
        Err(refus) => return Ok(refuser(&refus)),
    };
    let [actuelles, precedentes, a_l_import] = task::spawn_blocking(move || {
        let donnees = base.machine(id);
        let lire = |cle| donnees.meta::<Objet>(cle);
        coffeelink_store::Result::Ok([lire("checksums")?, lire("checksumsPrev")?, lire("checksumsAtImport")?])
    })
    .await??;
    Ok(Json(json!({
        "changed": differences(precedentes.as_ref(), actuelles.as_ref()),
        "stale": perimees(a_l_import.as_ref(), actuelles.as_ref()),
        "checksums": actuelles, "previous": precedentes, "atImport": a_l_import,
    }))
    .into_response())
}

pub async fn lire_sommes(runtime: Inject<Runtime>, Query(cible): Query<Cible>) -> Response {
    match runtime.lire_sommes(cible.machine.as_deref()) {
        Ok(Envoi { trame, enfilee }) => rendre(Ok(enfilee), json!({ "sent": true, "frameHex": hexa(&trame) })),
        Err(refus) => refuser(&refus),
    }
}

#[laravel::input]
struct DemandePresence {
    force: Option<bool>,
}

/// Fait venir l'état de la machine. Appelée d'office par une page, elle s'abstient si c'est inutile.
pub async fn presence(
    runtime: Inject<Runtime>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let vide = request.header("content-length").is_none_or(|n| n == "0");
    let force = !vide && request.json::<DemandePresence>()?.force.unwrap_or(false);
    Ok(match runtime.demander_presence(cible.machine.as_deref(), force) {
        Ok(Presence::Demandee(enfilee)) => rendre(Ok(enfilee), json!({ "started": true })),
        Ok(Presence::Inutile(raison, monitor)) => {
            Json(json!({ "skipped": true, "reason": raison, "lastMonitor": monitor })).into_response()
        }
        Err(refus) => refuser(&refus),
    })
}

#[laravel::input]
struct DemandeLecture {
    props: Option<Vec<String>>,
}

/// Lit des propriétés par leur nom. Le nom entre dans une adresse que la machine interprète.
pub async fn lire(runtime: Inject<Runtime>, Query(cible): Query<Cible>, request: Request) -> laravel::Result<Response> {
    let mut noms = request.json::<DemandeLecture>()?.props.unwrap_or_default();
    noms.retain(|nom| !nom.is_empty());
    let valide = |nom: &String| nom.len() <= NOM_MAX && nom.bytes().all(|o| o.is_ascii_alphanumeric() || o == b'_');
    let refus = if noms.is_empty() {
        Some("aucune propriété demandée")
    } else if noms.len() > PROPRIETES_MAX {
        Some("64 propriétés au plus par demande")
    } else if !noms.iter().all(valide) {
        Some("nom de propriété invalide : lettres, chiffres et _ seulement")
    } else {
        None
    };
    if let Some(refus) = refus {
        return Ok(erreur(StatusCode::BAD_REQUEST, refus));
    }
    let libelle = match noms.as_slice() {
        [seule] => format!("Lecture {seule}"),
        _ => format!("Lecture de {} propriétés", noms.len()),
    };
    let demande = runtime.lire_proprietes(cible.machine.as_deref(), &libelle, &noms);
    Ok(rendre(demande, json!({ "queued": noms.len(), "props": noms })))
}

#[laravel::query]
pub struct Depuis {
    depuis: Option<String>,
}

/// Le journal de toutes les machines, ou sa suite après la ligne `depuis`.
pub async fn journal(runtime: Inject<Runtime>, Query(demande): Query<Depuis>) -> Response {
    let Journaux { lignes, complet, jusqua } = runtime.journaux(demande.depuis.and_then(|d| d.parse().ok()));
    let lignes = lignes.into_iter().map(|(machine, l)| {
        let sens = match l.sens {
            Sens::Entrant => "in",
            Sens::Sortant => "out",
            Sens::Systeme => "sys",
        };
        json!({
            "id": l.id, "n": l.n, "t": l.at, "source": "machine", "dir": sens, "sujet": l.sujet,
            "resume": l.resume, "m": machine, "app": null, "repetitions": l.repetitions, "trame": null,
        })
    });
    Json(json!({ "lignes": lignes.collect::<Vec<_>>(), "complet": complet, "jusqu": jusqua })).into_response()
}

#[laravel::query]
pub struct Bac {
    source: Option<String>,
}

/// `source` est obligatoire : se tromper de journal effacerait l'instrument.
pub async fn vider_journal(runtime: Inject<Runtime>, Query(bac): Query<Bac>) -> Response {
    let efface = match bac.source.as_deref() {
        Some("machine") => runtime.vider_journaux(),
        // Le journal des applications n'existe qu'avec le multiplexeur, qui n'est pas porté.
        Some("apps") => 0,
        autre => {
            let message = format!("source de journal inconnue : {}", autre.unwrap_or("(absente)"));
            return erreur(StatusCode::BAD_REQUEST, &message);
        }
    };
    Json(json!({ "source": bac.source, "efface": efface })).into_response()
}
