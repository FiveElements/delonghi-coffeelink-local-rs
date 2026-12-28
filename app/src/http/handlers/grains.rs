//! Les profils de grains : lecture, choix, écriture, affinage, configurations mémorisées et visuels.

use std::time::{SystemTime, UNIX_EPOCH};

use coffeelink_runtime::protocole_grains::{self as protocole, Emplacement, Reglages};
use coffeelink_runtime::{Balayage, Enfilee, Refus, Runtime, photo};
use coffeelink_store::{Base, DonneesMachine, Objet};
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Value, json};

use super::{Cible, erreur, refuser};
use crate::grains::{self, Changement, Fiche};

/// Le dernier index que la machine peut avoir ; au-delà du sixième, on ne fait que demander.
const INDEX_MAX: i64 = 9;
/// Les emplacements qui peuvent porter un visuel.
const VISUEL_MAX: i64 = 6;
/// Une data URL pèse un tiers de plus que ses octets.
pub const CORPS_PHOTO: usize = photo::TAILLE_MAX * 7 / 5 + 1;
pub const CORPS: usize = 64 * 1024;

#[laravel::query]
pub struct Designation {
    machine: Option<String>,
    id: Option<String>,
    index: Option<i64>,
}

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Grains", props! { vue => runtime.vue() })
}

// --- corps des requêtes ---------------------------------------------------------------------------

/// Le corps tel qu'il est écrit : le framework rognerait les blancs d'un nom. Vide vaut `{}`.
fn corps(request: &Request) -> Result<Objet, Response> {
    let Some(brut) = request.content().filter(|brut| !brut.is_empty()) else { return Ok(Objet::new()) };
    serde_json::from_slice(brut)
        .map_err(|_| erreur(StatusCode::BAD_REQUEST, "corps JSON illisible : un objet est attendu"))
}

fn mal_forme(refus: &impl ToString) -> Response {
    erreur(StatusCode::BAD_REQUEST, &refus.to_string())
}

/// Un nombre entier, ou rien. Une fraction serait tronquée sans un mot par l'encodage.
fn entier(corps: &Objet, champ: &str) -> Option<i64> {
    let valeur = corps.get(champ)?;
    valeur.as_i64().or_else(|| valeur.as_f64().filter(|v| v.fract() == 0.0 && v.abs() < 1e9).map(|v| v as i64))
}

/// Hors de toutes les bornes quand le champ manque.
fn exige(corps: &Objet, champ: &str) -> i64 {
    entier(corps, champ).unwrap_or(i64::MIN)
}

fn reglages(corps: &Objet) -> Result<Reglages, Response> {
    let [mouture, temperature, arome] = ["grinder", "temperature", "aroma"].map(|champ| exige(corps, champ));
    Reglages::new(mouture, temperature, arome).map_err(|refus| mal_forme(&refus))
}

fn torrefaction(corps: &Objet) -> Result<Option<u8>, Response> {
    match corps.get("roast") {
        None | Some(Value::Null) => Ok(None),
        Some(_) => match u8::try_from(exige(corps, "roast")) {
            Ok(niveau @ 1..=4) => Ok(Some(niveau)),
            _ => Err(mal_forme(&"torréfaction inconnue (attendu 1, 2, 3, 4 ou aucune)")),
        },
    }
}

/// Absente, la photo ne change pas ; `null` la retire.
fn photo_envoyee(corps: &Objet) -> Result<Changement, Response> {
    match corps.get("image") {
        None => Ok(Changement::Aucun),
        Some(Value::Null) => Ok(Changement::Retirer),
        Some(valeur) => match photo::decoder(valeur.as_str().unwrap_or_default()) {
            Ok(photo) => Ok(Changement::Remplacer(photo)),
            Err(refus) => {
                let corps = json!({ "error": refus.to_string(), "maxBytes": photo::TAILLE_MAX });
                Err((StatusCode::BAD_REQUEST, Json(corps)).into_response())
            }
        },
    }
}

// --- outils ---------------------------------------------------------------------------------------

fn maintenant() -> i64 {
    let ecoule = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(ecoule.as_millis()).unwrap_or(i64::MAX)
}

/// Travaille sur la base d'une machine connue, dans un fil où Diesel peut bloquer.
async fn en_base<T: Send + 'static>(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    f: impl FnOnce(&DonneesMachine<'_>) -> coffeelink_store::Result<T> + Send + 'static,
) -> laravel::Result<Result<T, Response>> {
    let id = match runtime.identifiant(machine) {
        Ok(id) => id.to_owned(),
        Err(refus) => return Ok(Err(refuser(&refus))),
    };
    Ok(Ok(task::spawn_blocking(move || f(&base.machine(id))).await??))
}

/// Ce qui permet de suivre une tâche acceptée, ajouté à `details`.
fn acceptee(resultat: Result<Enfilee, Refus>, mut details: Value) -> Response {
    match resultat {
        Ok(enfilee) => {
            details["taskId"] = enfilee.id.into();
            details["position"] = enfilee.position.into();
            details["merged"] = enfilee.fusionnee.into();
            Json(details).into_response()
        }
        Err(refus) => refuser(&refus),
    }
}

// --- profils de la machine ------------------------------------------------------------------------

/// Les profils bruts, tels que la machine les a rendus.
pub async fn profils(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let lus = en_base(&runtime, base, cible.machine.as_deref(), |d| d.profils()).await?;
    Ok(lus.map_or_else(
        |refus| refus,
        |profils| {
            let par_index: Objet = profils.into_iter().map(|p| (p.index.to_string(), p.data.into())).collect();
            Json(json!({ "beanSystems": par_index })).into_response()
        },
    ))
}

/// Demande un profil à la machine.
pub async fn lire(runtime: Inject<Runtime>, Query(cible): Query<Cible>, request: Request) -> Response {
    let corps = match corps(&request) {
        Ok(corps) => corps,
        Err(refus) => return refus,
    };
    let index = if corps.contains_key("index") { exige(&corps, "index") } else { 1 };
    let Some(index) = u8::try_from(index).ok().filter(|&i| i64::from(i) <= INDEX_MAX) else {
        return mal_forme(&"index invalide");
    };
    acceptee(runtime.lire_grain(cible.machine.as_deref(), index), json!({ "sent": true, "index": index }))
}

/// Demande toute une plage de profils.
pub async fn balayer(runtime: Inject<Runtime>, Query(cible): Query<Cible>, request: Request) -> Response {
    let corps = match corps(&request) {
        Ok(corps) => corps,
        Err(refus) => return refus,
    };
    let borne = |champ, defaut| match corps.get(champ) {
        None | Some(Value::Null) => defaut,
        Some(_) => exige(&corps, champ),
    };
    let (premier, dernier) = (borne("from", 0), borne("to", 5));
    let (Ok(de), Ok(a)) = (u8::try_from(premier), u8::try_from(dernier)) else {
        return mal_forme(&"plage d'index invalide");
    };
    if dernier > INDEX_MAX || premier > dernier {
        return mal_forme(&"plage d'index invalide");
    }
    let details = json!({ "started": true, "from": de, "to": a });
    acceptee(runtime.lire_grains(cible.machine.as_deref(), de, a), details)
}

/// Tout ce que montre l'écran des grains.
pub async fn index(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let machine = cible.machine.as_deref();
    let seuil = match runtime.seuil_affinage(machine) {
        Ok(seuil) => seuil,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let id = runtime.identifiant(machine).unwrap_or_default().to_owned();
    let mut tableau = match en_base(&runtime, base, machine, move |m| grains::tableau(m, seuil)).await? {
        Ok(tableau) => tableau,
        Err(refus) => return Ok(refus),
    };
    let vue = runtime.vue();
    let balayage = vue.machines.iter().find(|m| m.id == id).and_then(|m| Balayage::de(&m.file));
    tableau["scan"] = json!(balayage);
    Ok(Json(tableau).into_response())
}

/// Écrit un profil dans la machine, ou le supprime. **Persistant.**
pub async fn ecrire(runtime: Inject<Runtime>, Query(cible): Query<Cible>, request: Request) -> Response {
    match preparer(&request) {
        Err(refus) => refus,
        Ok((emplacement, nom, reglages, visible)) => {
            let trame = protocole::ecriture(emplacement, &nom, reglages, visible);
            let details = json!({
                "sent": true,
                "frameHex": hexa(&trame),
                "wrote": {
                    "index": emplacement.index(), "name": nom, "visible": visible,
                    "grinder": reglages.mouture(), "temperature": reglages.temperature(), "aroma": reglages.arome(),
                },
            });
            let machine = cible.machine.as_deref();
            acceptee(runtime.ecrire_grain(machine, emplacement, &nom, reglages, visible), details)
        }
    }
}

fn preparer(request: &Request) -> Result<(Emplacement, String, Reglages, bool), Response> {
    let corps = corps(request)?;
    let emplacement = Emplacement::new(exige(&corps, "index")).map_err(|refus| mal_forme(&refus))?;
    let reglages = reglages(&corps)?;
    // Un nom oublié effacerait celui que la machine a retenu.
    let nom = corps.get("name").and_then(Value::as_str).ok_or_else(|| mal_forme(&"nom manquant"))?;
    let visible = match corps.get("visible") {
        None => true,
        Some(&Value::Bool(visible)) => visible,
        Some(_) => return Err(mal_forme(&"visible : vrai ou faux attendu")),
    };
    Ok((emplacement, protocole::tronquer_nom(nom), reglages, visible))
}

fn hexa(trame: &[u8]) -> String {
    trame.iter().map(|octet| format!("{octet:02x}")).collect::<Vec<_>>().join(" ")
}

/// Rend un profil actif : l'action `selectBean` de `/api/command`.
pub fn choisir(runtime: &Runtime, machine: Option<&str>, corps: &Objet) -> Response {
    let emplacement = match Emplacement::new(exige(corps, "beanId")) {
        Ok(emplacement) => emplacement,
        Err(refus) => return mal_forme(&refus),
    };
    let details = json!({
        "program": format!("Bean {}", emplacement.index()),
        "frameHex": hexa(&protocole::selection(emplacement)),
    });
    acceptee(runtime.choisir_grain(machine, emplacement), details)
}

/// Les actions sur la machine. Une seule pour l'instant : choisir le profil de grains actif.
pub async fn commander(runtime: Inject<Runtime>, Query(cible): Query<Cible>, request: Request) -> Response {
    match corps(&request) {
        Ok(corps) if corps.get("action") == Some(&json!("selectBean")) => {
            choisir(&runtime, cible.machine.as_deref(), &corps)
        }
        Ok(_) => mal_forme(&"action inconnue"),
        Err(refus) => refus,
    }
}

// --- calculs, sans machine ------------------------------------------------------------------------

/// Ce que la règle d'affinage donnerait. Rien n'est enregistré ni envoyé.
pub async fn simuler(request: Request) -> Response {
    let corps = match corps(&request) {
        Ok(corps) => corps,
        Err(refus) => return refus,
    };
    let [Some(mouture), Some(temperature), Some(arome)] =
        ["grinder", "temperature", "aroma"].map(|champ| entier(&corps, champ))
    else {
        return mal_forme(&"réglages actuels incomplets");
    };
    let ecoulement = corps.get("flowTime").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let (crema, gout) = (exige(&corps, "crema"), exige(&corps, "taste"));
    match protocole::affiner([mouture, temperature, arome], ecoulement, crema, gout) {
        Ok(affinage) => Json(affinage).into_response(),
        Err(refus) => mal_forme(&refus),
    }
}

/// Le premier réglage d'un café jamais goûté.
pub async fn composer(request: Request) -> Response {
    let corps = match corps(&request) {
        Ok(corps) => corps,
        Err(refus) => return refus,
    };
    match protocole::composer(exige(&corps, "melange"), exige(&corps, "torrefaction")) {
        Ok(grain) => Json(grain).into_response(),
        Err(refus) => mal_forme(&refus),
    }
}

// --- configurations mémorisées --------------------------------------------------------------------

pub async fn fiches(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let fiches = en_base(&runtime, base, cible.machine.as_deref(), grains::fiches).await?;
    Ok(fiches.map_or_else(|refus| refus, |fiches| Json(json!({ "presets": fiches })).into_response()))
}

pub async fn memoriser(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let fiche = match fiche(&request) {
        Ok(fiche) => fiche,
        Err(refus) => return Ok(refus),
    };
    let memorisee = en_base(&runtime, base, cible.machine.as_deref(), move |m| {
        let id = grains::memoriser(m, fiche, maintenant())?;
        Ok((id, grains::fiches(m)?))
    });
    Ok(match memorisee.await? {
        Ok((id, fiches)) => {
            let fiche = fiches.iter().find(|f| f.get("id").and_then(Value::as_str) == Some(id.as_str()));
            Json(json!({ "ok": true, "preset": fiche, "presets": fiches })).into_response()
        }
        Err(refus) => refus,
    })
}

/// Tout est contrôlé avant d'écrire : une photo refusée ne laisse pas une fiche à moitié changée.
fn fiche(request: &Request) -> Result<Fiche, Response> {
    let corps = corps(request)?;
    let texte = |champ: &str| corps.get(champ).and_then(Value::as_str).map(str::to_owned);
    Ok(Fiche {
        id: texte("id"),
        nom: texte("name").unwrap_or_default(),
        reglages: reglages(&corps)?,
        torrefaction: torrefaction(&corps)?,
        photo: photo_envoyee(&corps)?,
    })
}

pub async fn oublier(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Designation>,
) -> laravel::Result<Response> {
    let id = cible.id.unwrap_or_default();
    let oubliee = en_base(&runtime, base, cible.machine.as_deref(), move |m| {
        Ok((grains::oublier(m, &id, maintenant())?, grains::fiches(m)?))
    });
    Ok(match oubliee.await? {
        Ok((oubliee, fiches)) => Json(json!({ "removed": oubliee, "presets": fiches })).into_response(),
        Err(refus) => refus,
    })
}

// --- visuels --------------------------------------------------------------------------------------

/// Le visuel d'un emplacement : photo et torréfaction restent ici, la machine n'en sait rien.
pub async fn illustrer(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let (index, torrefaction, photo) = match visuel(&request) {
        Ok(visuel) => visuel,
        Err(refus) => return Ok(refus),
    };
    let change = en_base(&runtime, base, cible.machine.as_deref(), move |m| {
        grains::illustrer(m, index, torrefaction, photo, maintenant())
    });
    Ok(match change.await? {
        Ok(image) => {
            Json(json!({ "ok": true, "index": index, "roast": torrefaction, "imageAt": image })).into_response()
        }
        Err(refus) => refus,
    })
}

fn visuel(request: &Request) -> Result<(i64, Option<u8>, Changement), Response> {
    let corps = corps(request)?;
    let index = exige(&corps, "index");
    if !(1..=VISUEL_MAX).contains(&index) {
        return Err(mal_forme(&format!("emplacement hors bornes (1–{VISUEL_MAX})")));
    }
    Ok((index, torrefaction(&corps)?, photo_envoyee(&corps)?))
}

pub async fn photo_emplacement(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Designation>,
    request: Request,
) -> laravel::Result<Response> {
    let cle = cible.index.map(grains::cle_emplacement).unwrap_or_default();
    servir_photo(&runtime, base, cible.machine.as_deref(), cle, &request).await
}

pub async fn photo_fiche(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Designation>,
    request: Request,
) -> laravel::Result<Response> {
    let cle = cible.id.unwrap_or_default();
    servir_photo(&runtime, base, cible.machine.as_deref(), cle, &request).await
}

/// Revalidée à chaque affichage : l'adresse ne change pas quand on remplace la photo.
async fn servir_photo(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    cle: String,
    request: &Request,
) -> laravel::Result<Response> {
    let lue = en_base(runtime, base, machine, {
        let cle = cle.clone();
        move |m| m.image(&cle)
    });
    let image = match lue.await? {
        Ok(Some(image)) => image,
        Ok(None) => return Ok(erreur(StatusCode::NOT_FOUND, "aucune image")),
        Err(refus) => return Ok(refus),
    };
    let etiquette = format!("\"{cle}-{}\"", image.at);
    let connue = request.header("if-none-match") == Some(etiquette.as_str());
    let reponse = if connue {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        image.octets.into_response().with_header("content-type", image.mime)
    };
    Ok(reponse.with_headers([
        ("etag", etiquette.as_str()),
        ("cache-control", "private, max-age=0, must-revalidate"),
        ("x-content-type-options", "nosniff"),
    ]))
}
