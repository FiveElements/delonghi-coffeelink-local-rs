//! Le catalogue, les profils et le modèle : ce qui en est enregistré, et la demande de les relire.

use coffeelink_core::recettes::{NOMS_PROFILS, NOMS_RECETTES, SERIE};
use coffeelink_runtime::{Enfilee, Refus, Runtime};
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use super::statistiques::TOUTES_LES_PLAGES;
use super::{Cible, charger, erreur, refuser};
use crate::boissons::{Lu, ordres_de_profil, proprietes_de_profil};

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Boissons", props! { vue => runtime.vue() })
}

#[laravel::query]
pub struct Profil {
    pub(super) profile: Option<u8>,
}

pub async fn index(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    Query(demande): Query<Profil>,
) -> laravel::Result<Response> {
    let lu = match charger(&runtime, base, cible.machine.as_deref()).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let profil = demande.profile.unwrap_or(1);
    if !(1..=lu.profils()).contains(&profil) {
        return Ok(profil_invalide(&lu, profil));
    }
    Ok(Json(lu.vue_boissons(profil)).into_response())
}

pub async fn profils(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let lu = charger(&runtime, base, cible.machine.as_deref()).await?;
    Ok(lu.map_or_else(|refus| refus, |lu| Json(lu.vue_profils()).into_response()))
}

pub async fn modele(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let lu = charger(&runtime, base, cible.machine.as_deref()).await?;
    Ok(lu.map_or_else(|refus| refus, |lu| Json(lu.vue_modele()).into_response()))
}

/// Demande à la machine son numéro de série, d'où se déduit son modèle.
pub async fn lire_modele(runtime: Inject<Runtime>, Query(cible): Query<Cible>) -> Response {
    let demande = demander_modele(&runtime, cible.machine.as_deref());
    rendre(demande, json!({ "queued": true, "prop": SERIE }))
}

fn demander_modele(runtime: &Runtime, machine: Option<&str>) -> Result<Enfilee, Refus> {
    runtime.lire_proprietes(machine, "Modèle (numéro de série)", &[SERIE.to_owned()])
}

#[laravel::input]
#[serde(rename_all = "camelCase")]
struct Lecture {
    profile_id: Option<u8>,
    /// `bounds`, `values`, ou les deux.
    what: Option<String>,
    beverage_ids: Option<Vec<u8>>,
}

pub async fn lire(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: Lecture = request.json()?;
    let lu = match charger(&runtime, base, cible.machine.as_deref()).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let profil = demande.profile_id.unwrap_or(1);
    if !(1..=lu.profils()).contains(&profil) {
        return Ok(profil_invalide(&lu, profil));
    }
    let quoi = demande.what.as_deref().unwrap_or("all");
    let (bornes, valeurs) = match quoi {
        "all" => (true, true),
        "bounds" => (true, false),
        "values" => (false, true),
        _ => return Ok(erreur(StatusCode::BAD_REQUEST, "what : bounds, values ou all attendu")),
    };
    let ids = demande.beverage_ids.filter(|ids| !ids.is_empty());
    let noms = lu.proprietes(ids.as_deref(), profil, bornes, valeurs);
    if noms.is_empty() {
        return Ok(erreur(StatusCode::BAD_REQUEST, "rien à lire"));
    }
    let enfilee = runtime.lire_proprietes(cible.machine.as_deref(), &format!("Boissons · profil {profil}"), &noms);
    Ok(rendre(enfilee, json!({ "queued": noms.len(), "profileId": profil, "what": quoi })))
}

#[laravel::input]
struct LectureProfils {
    /// `names`, `customNames`, `order`, ou tout.
    what: Option<String>,
}

pub async fn lire_profils(
    runtime: Inject<Runtime>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: LectureProfils = request.json()?;
    let quoi = demande.what.as_deref().unwrap_or("all");
    let noms: Vec<String> = match quoi {
        "all" => proprietes_de_profil(),
        "names" => NOMS_PROFILS.map(str::to_owned).into(),
        "customNames" => NOMS_RECETTES.map(str::to_owned).into(),
        "order" => ordres_de_profil().collect(),
        _ => return Ok(erreur(StatusCode::BAD_REQUEST, "what : names, customNames, order ou all attendu")),
    };
    let enfilee = runtime.lire_proprietes(cible.machine.as_deref(), &format!("Profils · {quoi}"), &noms);
    Ok(rendre(enfilee, json!({ "queued": noms.len(), "what": quoi })))
}

/// Tout relire en une fois, ce qui sert le plus tôt d'abord. Rien n'est préparé ni écrit.
pub async fn tout_lire(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let machine = cible.machine.as_deref();
    let lu = match charger(&runtime, base, machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let profil = lu.profil_actif();
    let boissons = lu.proprietes(None, profil, true, true);
    let taches = || {
        Ok([
            runtime.lire_etat(machine)?,
            demander_modele(&runtime, machine)?,
            runtime.lire_proprietes(machine, "Profils · noms et ordre", &proprietes_de_profil())?,
            runtime.lire_proprietes(machine, &format!("Boissons · profil {profil}"), &boissons)?,
            runtime.lire_sommes(machine)?.enfilee,
            runtime.lire_statistiques(machine, &TOUTES_LES_PLAGES, false)?,
        ])
    };
    Ok(match taches() {
        Ok(taches) => {
            let taches = taches.map(|t| json!({ "id": t.id, "position": t.position }));
            Json(json!({ "count": taches.len(), "tasks": taches, "profileId": profil })).into_response()
        }
        Err(refus) => refuser(&refus),
    })
}

fn profil_invalide(lu: &Lu, profil: u8) -> Response {
    let message = format!("profil {profil} invalide (ce modèle en a {})", lu.profils());
    erreur(StatusCode::BAD_REQUEST, &message)
}

/// Une demande mise en file, et sa place : l'interface suit alors la sienne.
pub(super) fn rendre(demande: Result<Enfilee, Refus>, mut corps: Value) -> Response {
    match demande {
        Ok(enfilee) => {
            corps["taskId"] = enfilee.id.into();
            corps["position"] = enfilee.position.into();
            corps["merged"] = enfilee.fusionnee.into();
            Json(corps).into_response()
        }
        Err(refus) => refuser(&refus),
    }
}
