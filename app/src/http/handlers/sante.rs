//! Ce serveur peut-il faire son travail ? `/up` dit seulement que le processus répond.

use std::time::Duration;

use coffeelink_runtime::Runtime;
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use laravel::task;
use serde_json::json;

use crate::enregistrement::Enregistreur;

/// Une base bloquée ne répond pas : le dire avant que Docker n'abandonne, à 5 s.
const DELAI_BASE: Duration = Duration::from_secs(3);

/// Une machine absente, éteinte ou injoignable est normale : elle ne compte pas ici. La cause d'une
/// panne n'est pas donnée non plus, seulement son endroit ; elle est dans le journal.
pub async fn show(runtime: Inject<Runtime>, base: Inject<Base>, enregistreur: Inject<Enregistreur>) -> Response {
    let lecture = tokio::time::timeout(DELAI_BASE, task::spawn_blocking(move || base.machines()));
    let base = match lecture.await {
        Ok(Ok(Ok(_))) => true,
        Ok(Ok(Err(erreur))) => {
            tracing::error!(%erreur, "santé : base illisible");
            false
        }
        _ => {
            tracing::error!("santé : la base ne répond pas");
            false
        }
    };
    let (port, enregistrement) = (runtime.port_ouvert(), enregistreur.est_vivant());
    let sain = port && base && enregistrement;
    let corps = json!({
        "status": if sain { "ok" } else { "degraded" },
        "checks": { "devicePort": port, "database": base, "recorder": enregistrement },
    });
    (if sain { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE }, Json(corps)).into_response()
}
