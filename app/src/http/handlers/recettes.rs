//! Les recettes personnelles, gardées ici et jamais écrites sur la machine.

use coffeelink_core::boisson::Reglage;
use coffeelink_runtime::Runtime;
use coffeelink_store::{Base, Objet, Recette};
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Value, json};

use super::commande::{Parametre, reglages};
use super::{Cible, charger, erreur, maintenant};
use crate::boissons::Lu;

const NOM_MAX: usize = 60;
const ID_MAX: usize = 64;

pub async fn index(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
) -> laravel::Result<Response> {
    match charger(&runtime, base.clone(), cible.machine.as_deref()).await? {
        Ok(lu) => toutes(&runtime, base, cible.machine.as_deref(), &lu).await,
        Err(refus) => Ok(refus),
    }
}

#[laravel::input]
#[serde(rename_all = "camelCase")]
struct Demande {
    id: Option<String>,
    name: Option<String>,
    beverage_id: u8,
    profile_id: Option<u8>,
    #[serde(default)]
    params: Vec<Parametre>,
    icon: Option<u8>,
}

/// Crée ou remplace une recette. Elle n'est rangée que si la machine l'accepterait.
pub async fn store(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: Demande = request.json()?;
    let machine = cible.machine.as_deref();
    let lu = match charger(&runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let refus = |message: &str| Ok(erreur(StatusCode::BAD_REQUEST, message));
    let Some(id) = demande.id.filter(|id| !id.is_empty() && id.len() <= ID_MAX) else {
        return refus("id de recette manquant ou trop long");
    };
    let Some(nom) = demande.name.filter(|n| !n.is_empty() && n.chars().count() <= NOM_MAX) else {
        return refus("nom de recette manquant ou trop long");
    };
    let Some(boisson) = lu.catalogue.boisson(demande.beverage_id) else {
        return refus(&format!("boisson {} inconnue sur {}", demande.beverage_id, lu.catalogue.modele.r#type));
    };
    let (profil, reglages) = (demande.profile_id.unwrap_or(1), reglages(&demande.params));
    if let Err(motif) = lu.verifier(boisson, profil, &reglages) {
        return refus(&motif.to_string());
    }
    let data: Objet = [
        ("id", json!(id)),
        ("name", json!(nom)),
        ("beverageId", json!(boisson.id)),
        ("profileId", json!(profil)),
        ("params", json!(reglages)),
        ("icon", json!(demande.icon)),
        ("apercu", lu.apercu(boisson)),
    ]
    .into_iter()
    .map(|(cle, valeur)| (cle.to_owned(), valeur))
    .collect();
    let recette = Recette { id, at: maintenant(), data };
    ecrire(&runtime, base.clone(), machine, move |m| m.enregistrer_recette(&recette)).await?;
    toutes(&runtime, base, machine, &lu).await
}

#[laravel::query]
pub struct Designee {
    id: Option<String>,
}

pub async fn destroy(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    Query(designee): Query<Designee>,
) -> laravel::Result<Response> {
    let machine = cible.machine.as_deref();
    let lu = match charger(&runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let Some(id) = designee.id else { return Ok(erreur(StatusCode::BAD_REQUEST, "id de recette manquant")) };
    ecrire(&runtime, base.clone(), machine, move |m| m.supprimer_recette(&id).map(drop)).await?;
    toutes(&runtime, base, machine, &lu).await
}

async fn toutes(runtime: &Runtime, base: Inject<Base>, machine: Option<&str>, lu: &Lu) -> laravel::Result<Response> {
    let mut vue = lu.vue_recettes(&lister(runtime, base, machine).await?);
    crate::profils::ajouter_transferts(lu, &mut vue);
    Ok(Json(vue).into_response())
}

/// Les recettes d'une machine déjà reconnue ; aucune si elle ne l'est pas.
pub(super) async fn lister(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
) -> laravel::Result<Vec<Recette>> {
    let Ok(id) = runtime.identifiant(machine) else { return Ok(Vec::new()) };
    Ok(task::spawn_blocking(move || base.machine(id).recettes()).await??)
}

async fn ecrire(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    f: impl FnOnce(&coffeelink_store::DonneesMachine<'_>) -> coffeelink_store::Result<()> + Send + 'static,
) -> laravel::Result<()> {
    let Ok(id) = runtime.identifiant(machine) else { return Ok(()) };
    let machine = id.clone();
    task::spawn_blocking(move || f(&base.machine(id))).await??;
    // Les autres écrans ouverts relisent leurs recettes.
    runtime.signaler_enregistrement(&machine);
    Ok(())
}

/// Le refus à rendre si la recette n'est plus celle que l'interface a montrée.
pub(super) fn changee(recette: &Recette, montree: Option<i64>) -> Option<Response> {
    let message = "cette recette vient d'être modifiée ailleurs : la relire avant de confirmer";
    montree.is_some_and(|at| at != recette.at).then(|| erreur(StatusCode::CONFLICT, message))
}

/// La boisson, le profil et les réglages d'une recette. `None` plutôt qu'une recette à moitié lue.
pub(super) fn contenu(recette: &Recette) -> Option<(u8, u8, Vec<Reglage>)> {
    let octet = |cle: &str| u8::try_from(recette.data.get(cle)?.as_u64()?).ok();
    let reglages = match recette.data.get("params") {
        None | Some(Value::Null) => Vec::new(),
        Some(params) => serde_json::from_value(params.clone()).ok()?,
    };
    Some((octet("beverageId")?, octet("profileId")?, reglages))
}
