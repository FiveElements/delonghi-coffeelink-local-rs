//! Les jetons d'accès MCP : les créer, les voir, les révoquer. Ils n'appartiennent à aucune machine.

use coffeelink_runtime::Runtime;
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Map, Value, json};

use super::{erreur, maintenant};
use crate::jetons;

const NOM_MAX: usize = 60;

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Jetons", props! { vue => runtime.vue() })
}

pub async fn index(base: Inject<Base>) -> laravel::Result<Json<Value>> {
    let connus = task::spawn_blocking(move || base.jetons()).await??;
    let natures: Map<_, _> = jetons::CATEGORIES.iter().map(|(c, n)| ((*c).to_owned(), json!(n))).collect();
    Ok(Json(json!({
        "tokens": connus.iter().map(jetons::vue).collect::<Vec<_>>(),
        "categories": jetons::CATEGORIES.map(|(categorie, _)| categorie),
        "naturesParCategorie": natures,
    })))
}

#[laravel::input]
struct Demande {
    name: Option<String>,
    #[serde(default)]
    scopes: Vec<String>,
}

pub async fn store(runtime: Inject<Runtime>, base: Inject<Base>, request: Request) -> laravel::Result<Response> {
    let Demande { name, scopes } = request.json()?;
    let refus = |message: &str| Ok(erreur(StatusCode::BAD_REQUEST, message));
    let nom = name.unwrap_or_default().trim().to_owned();
    if nom.is_empty() {
        return refus("nom de jeton requis");
    }
    if nom.chars().count() > NOM_MAX {
        return refus(&format!("nom de jeton limité à {NOM_MAX} caractères"));
    }
    if !scopes.iter().all(|s| jetons::portee_valide(s)) {
        let categories = jetons::CATEGORIES.map(|(categorie, _)| categorie).join(", ");
        return refus(&format!("portée invalide : attendu categorie:nature parmi {categories}"));
    }
    let resume = format!("créé « {nom} » ({} portée(s))", scopes.len());
    let cree = task::spawn_blocking(move || jetons::creer(&base, &nom, &scopes, maintenant())).await??;
    runtime.noter_serveur("jeton MCP", resume);
    // Le seul passage du jeton en clair : aucun cache ne doit le retenir.
    Ok((StatusCode::CREATED, Json(cree)).into_response().with_header("cache-control", "no-store"))
}

pub async fn destroy(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Params(id): Params<String>,
) -> laravel::Result<Response> {
    let Ok(id) = id.parse::<i64>() else {
        return Ok(erreur(StatusCode::BAD_REQUEST, "identifiant de jeton invalide"));
    };
    if !task::spawn_blocking(move || base.revoquer_jeton(id, maintenant())).await?? {
        let corps = json!({ "revoked": false, "error": "jeton inconnu, ou déjà révoqué" });
        return Ok((StatusCode::NOT_FOUND, Json(corps)).into_response());
    }
    runtime.noter_serveur("jeton MCP", format!("révoqué #{id}"));
    Ok(Json(json!({ "revoked": true })).into_response())
}
