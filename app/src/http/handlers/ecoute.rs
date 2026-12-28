use coffeelink_runtime::{Refus, Runtime};
use laravel::http::IntoResponse;
use laravel::prelude::*;

use super::{Cible, refuser};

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
    match resultat {
        Ok(()) => Json(runtime.vue()).into_response(),
        Err(refus) => refuser(&refus),
    }
}
