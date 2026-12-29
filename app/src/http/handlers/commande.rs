//! Ce qui agit sur la machine : préparer, arrêter, allumer, éteindre, choisir un profil.
//!
//! Toute demande est contrôlée avant qu'une trame n'existe ; le runtime refuse ensuite tout ce qui
//! n'est pas autorisé.

use coffeelink_core::boisson::Reglage;
use coffeelink_core::ecam::hexa;
use coffeelink_core::recettes::ordres;
use coffeelink_runtime::{Envoi, Refus, Runtime};
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Value, json};

use super::boissons::rendre;
use super::{Cible, charger, erreur, maintenant, refuser};

/// Aucun modèle n'en a davantage.
const PROFILS_MAX: u8 = 5;

#[laravel::input]
pub(super) struct Parametre {
    id: u8,
    value: u16,
}

pub(super) fn reglages(parametres: &[Parametre]) -> Vec<Reglage> {
    parametres.iter().map(|p| Reglage { id: p.id, value: p.value }).collect()
}

#[laravel::input]
#[serde(rename_all = "camelCase")]
pub(super) struct Demande {
    action: String,
    beverage_id: Option<u8>,
    pub(super) profile_id: Option<u8>,
    pub(super) recipe_id: Option<String>,
    params: Option<Vec<Parametre>>,
    task_id: Option<String>,
    /// L'emplacement personnel où transférer une recette.
    pub(super) slot: Option<u8>,
    /// La version de la recette que l'interface a montrée.
    pub(super) recipe_updated_at: Option<i64>,
}

pub async fn store(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: Demande = request.json()?;
    // Fixée une fois pour toutes : celle par défaut peut changer pendant qu'on lit la base.
    let machine = match runtime.identifiant(cible.machine.as_deref()) {
        Ok(id) => id,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let machine = Some(machine.as_str());
    match demande.action.as_str() {
        // Avant tout le reste, et sans attendre la base : la machine coule peut-être.
        "stop" => {
            let (boisson, profil) = (demande.beverage_id.unwrap_or(1), demande.profile_id.unwrap_or(1));
            Ok(repondre("Arrêt", runtime.arreter(machine, boisson, profil)))
        }
        "on" => {
            let profil = profil_retenu(&runtime, base, machine).await;
            Ok(repondre("Allumer", runtime.alimenter(machine, true, profil)))
        }
        "off" => Ok(repondre("Éteindre", runtime.alimenter(machine, false, None))),
        "clear" => Ok(match runtime.annuler(machine, demande.task_id.as_deref()) {
            Ok(annulees) => Json(json!({ "cleared": annulees })).into_response(),
            Err(refus) => refuser(&refus),
        }),
        "dispense" => preparer(&runtime, base, machine, demande).await,
        "selectBean" => Ok(super::grains::commander(&runtime, machine, &request)),
        "saveToProfile" => {
            let params = demande.params.unwrap_or_default();
            super::profils::enregistrer(&runtime, base, machine, demande.beverage_id, demande.profile_id, params).await
        }
        "transferToSlot" => super::profils::transferer(&runtime, base, machine, &demande).await,
        "selectProfile" => choisir_profil(&runtime, base, machine, demande.profile_id).await,
        _ => Ok(erreur(StatusCode::BAD_REQUEST, "action inconnue")),
    }
}

async fn preparer(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    demande: Demande,
) -> laravel::Result<Response> {
    let lu = match charger(runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let (boisson, profil, reglages) = if let Some(recette) = demande.recipe_id {
        let recettes = super::recettes::lister(runtime, base.clone(), machine).await?;
        let Some(recette) = recettes.into_iter().find(|r| r.id == recette) else {
            return Ok(erreur(StatusCode::NOT_FOUND, "recette inconnue"));
        };
        if let Some(refus) = super::recettes::changee(&recette, demande.recipe_updated_at) {
            return Ok(refus);
        }
        match super::recettes::contenu(&recette) {
            Some(contenu) => contenu,
            None => return Ok(erreur(StatusCode::BAD_REQUEST, "recette illisible : la modifier avant de la préparer")),
        }
    } else {
        // Aucune valeur par défaut : une boisson oubliée ne doit pas devenir un espresso.
        let (Some(boisson), Some(profil)) = (demande.beverage_id, demande.profile_id) else {
            return Ok(erreur(StatusCode::BAD_REQUEST, "beverageId et profileId, ou recipeId, sont attendus"));
        };
        (boisson, profil, reglages(&demande.params.unwrap_or_default()))
    };
    let Some(boisson) = lu.catalogue.boisson(boisson) else {
        let message = format!("boisson {boisson} inconnue sur {}", lu.catalogue.modele.r#type);
        return Ok(erreur(StatusCode::BAD_REQUEST, &message));
    };
    if let Err(refus) = lu.verifier(boisson, profil, &reglages) {
        return Ok(erreur(StatusCode::BAD_REQUEST, &refus.to_string()));
    }
    let nom = lu.nom(boisson);
    let envoi = runtime.preparer(machine, &nom, boisson.id, profil, lu.action(boisson, &reglages), &reglages);
    if envoi.is_ok() {
        retenir_profil(runtime, base, machine, profil).await?;
    }
    Ok(repondre(&format!("Préparer {nom}"), envoi))
}

async fn choisir_profil(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    profil: Option<u8>,
) -> laravel::Result<Response> {
    let lu = match charger(runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let Some(profil) = profil.filter(|p| (1..=lu.profils()).contains(p)) else {
        return Ok(erreur(StatusCode::BAD_REQUEST, &format!("profil invalide (1 à {})", lu.profils())));
    };
    let envoi = runtime.choisir_profil(machine, profil);
    if envoi.is_ok() {
        retenir_profil(runtime, base, machine, profil).await?;
        // L'ordre d'affichage montré ensuite doit être celui de ce profil. Une file pleine n'y change rien.
        let _ =
            runtime.lire_proprietes(machine, &format!("Ordre d'affichage du profil {profil}"), &ordres(profil)[..1]);
    }
    Ok(repondre(&format!("Profil {profil}"), envoi))
}

/// Le dernier profil imposé à la machine, s'il y en a un. Une base illisible n'empêche pas d'allumer.
async fn profil_retenu(runtime: &Runtime, base: Inject<Base>, machine: Option<&str>) -> Option<u8> {
    let id = runtime.identifiant(machine).ok()?;
    let lu = task::spawn_blocking(move || base.machine(id).meta::<Value>("activeProfile")).await.ok()?;
    u8::try_from(lu.ok()??.get("id")?.as_u64()?).ok().filter(|p| (1..=PROFILS_MAX).contains(p))
}

/// La machine ne dit pas quel profil est actif : on retient le dernier qu'on lui a imposé.
async fn retenir_profil(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    profil: u8,
) -> laravel::Result<()> {
    let Ok(id) = runtime.identifiant(machine) else { return Ok(()) };
    let at = maintenant();
    let valeur = json!({ "id": profil, "confirmed": true, "at": at });
    // La commande est déjà partie : ne pas pouvoir le retenir ne doit pas la faire passer pour refusée.
    if let Err(erreur) =
        task::spawn_blocking(move || base.machine(id).definir_meta("activeProfile", &valeur, at)).await?
    {
        laravel::report(erreur);
    }
    Ok(())
}

fn repondre(programme: &str, envoi: Result<Envoi, Refus>) -> Response {
    let (trame, demande) = match envoi {
        Ok(Envoi { trame, enfilee }) => (hexa(&trame), Ok(enfilee)),
        Err(refus) => (String::new(), Err(refus)),
    };
    rendre(demande, json!({ "program": programme, "frameHex": trame }))
}
