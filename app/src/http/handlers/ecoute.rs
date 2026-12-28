use coffeelink_runtime::{Refus, Runtime};
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use serde_json::json;

/// La machine visée ; celle par défaut si le paramètre manque.
#[laravel::query]
pub struct Cible {
    machine: Option<String>,
}

/// S'annonce à la machine. Refuse tant qu'un réglage manque, plutôt que d'annoncer un faux succès.
pub async fn store(runtime: Inject<Runtime>, Query(cible): Query<Cible>) -> Response {
    let resultat = runtime.ecouter(cible.machine.as_deref());
    repondre(&runtime, resultat)
}

pub async fn destroy(runtime: Inject<Runtime>, Query(cible): Query<Cible>) -> Response {
    let resultat = runtime.arreter_ecoute(cible.machine.as_deref());
    repondre(&runtime, resultat)
}

fn repondre(runtime: &Runtime, resultat: Result<(), Refus>) -> Response {
    let Err(refus) = resultat else { return Json(runtime.vue()).into_response() };
    let statut = match refus {
        Refus::MachineInconnue(_) => StatusCode::NOT_FOUND,
        Refus::Impossible(_) => StatusCode::CONFLICT,
    };
    (statut, Json(json!({ "error": refus.to_string() }))).into_response()
}
