use coffeelink_runtime::Refus;
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use serde_json::json;

pub mod ecoute;
pub mod etat;
pub mod grains;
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

fn erreur(statut: StatusCode, message: &str) -> Response {
    (statut, Json(json!({ "error": message }))).into_response()
}
