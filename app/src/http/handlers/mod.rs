use std::time::{SystemTime, UNIX_EPOCH};

use coffeelink_runtime::{Refus, Runtime};
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use laravel::task;
use serde_json::json;

use crate::boissons::Lu;

pub mod boissons;
pub mod commande;
pub mod ecoute;
pub mod etat;
pub mod grains;
pub mod profils;
pub mod recettes;
pub mod reglages;
pub mod statistiques;

/// La machine visée ; celle par défaut si le paramètre manque.
#[laravel::query]
pub struct Cible {
    machine: Option<String>,
}

fn refuser(refus: &Refus) -> Response {
    let statut = match refus {
        Refus::MachineInconnue(_) => StatusCode::NOT_FOUND,
        Refus::Impossible(_) => StatusCode::CONFLICT,
    };
    erreur(statut, &refus.to_string())
}

/// Ce que la base sait des boissons d'une machine, ou la réponse qui dit qu'elle est inconnue.
async fn charger(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
) -> laravel::Result<Result<Lu, Response>> {
    let id = match runtime.identifiant(machine) {
        Ok(id) => id.to_owned(),
        Err(refus) => return Ok(Err(refuser(&refus))),
    };
    Ok(Ok(task::spawn_blocking(move || Lu::charger(&base, &id)).await??))
}

/// En millisecondes Unix.
fn maintenant() -> i64 {
    let ecoule = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(ecoule.as_millis()).unwrap_or(i64::MAX)
}

fn erreur(statut: StatusCode, message: &str) -> Response {
    (statut, Json(json!({ "error": message }))).into_response()
}
