//! Les réglages de la machine : ce qui en est connu, leur lecture et leur écriture.

use std::sync::{Mutex, PoisonError};

use coffeelink_core::ecam::hexa;
use coffeelink_core::reglages::Refus as RefusReglage;
use coffeelink_runtime::{Refus, Runtime};
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;
use serde_json::json;

use super::boissons::rendre;
use super::profils::{a_lire, mal_forme, modele_connu};
use super::{Cible, charger, erreur, maintenant, refuser};
use crate::reglages::{self, Releve, SOURCE_ECRITE};

/// Une option se calcule sur l'octet connu : deux écritures à la fois s'annuleraient.
static ECRITURE: Mutex<()> = Mutex::new(());

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Reglages", props! { vue => runtime.vue() })
}

pub async fn index(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let machine = cible.machine.as_deref();
    let (id, generation) = match (runtime.identifiant(machine), runtime.generation(machine)) {
        (Ok(id), Ok(generation)) => (id.to_owned(), generation),
        (Err(refus), _) | (_, Err(refus)) => return Ok(refuser(&refus)),
    };
    let lu = match charger(&runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let releve = task::spawn_blocking(move || Releve::charger(&base.machine(id))).await??;
    Ok(Json(reglages::vue(&releve, &lu.catalogue, generation, maintenant())).into_response())
}

/// Demande tous les réglages à la machine, sans rien y changer.
pub async fn lire(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    let machine = cible.machine.as_deref();
    let lu = match charger(&runtime, base, machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    Ok(match runtime.lire_reglages(machine, reglages::declare(&lu.catalogue, "time_settings")) {
        Ok(taches) => {
            let taches: Vec<_> = taches.iter().map(|t| json!({ "id": t.id, "position": t.position })).collect();
            Json(json!({ "count": taches.len(), "tasks": taches })).into_response()
        }
        Err(refus) => refuser(&refus),
    })
}

#[laravel::input]
struct Ecriture {
    cle: String,
    /// Pour un réglage.
    value: Option<i64>,
    /// Pour une option.
    on: Option<bool>,
}

/// Écrit un réglage dans la machine, pour de bon.
pub async fn ecrire(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: Ecriture = request.json()?;
    let lu = match charger(&runtime, base.clone(), cible.machine.as_deref()).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    if let Err(refus) = modele_connu(&lu) {
        return Ok(refus);
    }
    let runtime = Runtime::clone(&runtime);
    task::spawn_blocking(move || {
        let machine = cible.machine.as_deref();
        let _verrou = ECRITURE.lock().unwrap_or_else(PoisonError::into_inner);
        let en_cours = runtime.reglages_en_cours(machine);
        let id = match (runtime.identifiant(machine), en_cours) {
            (Ok(id), Ok(false)) => id,
            (Ok(_), Ok(true)) => {
                let refus = "un réglage est en cours d'écriture ou de lecture : attendre qu'il soit relu";
                return Ok(erreur(StatusCode::CONFLICT, refus));
            }
            (Err(refus), _) | (_, Err(refus)) => return Ok(refuser(&refus)),
        };
        let donnees = base.machine(id);
        let releve = Releve::charger(&donnees)?;
        let ordre =
            match reglages::preparer(&releve, &lu.catalogue, &demande.cle, demande.value, demande.on, maintenant()) {
                Ok(ordre) => ordre,
                Err(refus @ RefusReglage::NonLu(_)) => return Ok(a_lire(&refus)),
                Err(refus) => return Ok(mal_forme(&refus)),
            };
        let enfilee: Result<_, Refus> = runtime.ecrire_reglage(machine, &ordre);
        let (adresse, valeur) = (ordre.adresse(), ordre.valeur());
        if enfilee.is_ok()
            && let Err(e) = donnees.noter_reglages(&[(adresse.into(), valeur.into())], SOURCE_ECRITE, maintenant())
        {
            // La commande est acceptée : ne pas pouvoir le noter ne doit pas la faire passer pour refusée.
            laravel::report(e);
        }
        let corps = json!({ "sent": true, "addr": adresse, "value": valeur, "frameHex": hexa(&ordre.trame()) });
        Ok(rendre(enfilee, corps))
    })
    .await?
}

#[laravel::input]
struct Mode {
    mode: usize,
}

/// Demande l'état sous une forme que nous ne savons pas lire, pour en voir les octets.
pub async fn mode(runtime: Inject<Runtime>, Query(cible): Query<Cible>, request: Request) -> laravel::Result<Response> {
    let Mode { mode } = request.json()?;
    let machine = cible.machine.as_deref();
    if mode > 2 {
        return Ok(erreur(StatusCode::BAD_REQUEST, "mode attendu : 0, 1 ou 2"));
    }
    let resultat = runtime.demander_mode(machine, mode).and_then(|d| Ok((d, runtime.derniere_reponse(machine)?)));
    Ok(match resultat {
        Ok(((trame, enfilee), derniere)) => {
            let corps = json!({
                "sent": true, "mode": mode, "cmd": trame[2], "frameHex": hexa(&trame), "lastDataResponse": derniere,
            });
            rendre(Ok(enfilee), corps)
        }
        Err(refus) => refuser(&refus),
    })
}
