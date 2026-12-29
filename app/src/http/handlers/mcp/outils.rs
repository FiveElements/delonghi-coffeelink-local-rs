//! Le catalogue des outils MCP.
//!
//! Un outil n'a pas de logique propre : il appelle le handler de la route HTTP équivalente, avec ses
//! contrôles et ses refus. Pour en ajouter un, déclarer ses arguments et une entrée d'[`OUTILS`].

use std::pin::Pin;
use std::sync::{Arc, LazyLock};

use coffeelink_runtime::{Runtime, VueMachine};
use coffeelink_store::Base;
use laravel::axum::body::{self, Body};
use laravel::axum::http;
use laravel::http::{IntoResponse, StatusCode};
use laravel::prelude::*;
use rmcp::handler::server::common::schema_for_type;
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use rmcp::schemars::{self, JsonSchema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::{
    Cible, boissons, commande, erreur, grains, profils, recettes, refuser, reglages, statistiques, systeme,
};
use crate::parc::Parc;

#[derive(Clone)]
pub struct Services {
    pub runtime: Inject<Runtime>,
    pub base: Inject<Base>,
    pub parc: Inject<Parc>,
}

type Retour = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;

pub struct Outil {
    pub nom: &'static str,
    /// `catégorie:nature`. Un outil de lecture ne met jamais rien en file pour la machine.
    pub portee: &'static str,
    description: &'static str,
    schema: fn() -> Arc<JsonObject>,
    appel: Box<dyn Fn(Services, JsonObject) -> Retour + Send + Sync>,
}

impl Outil {
    fn new<A, F, R>(nom: &'static str, portee: &'static str, description: &'static str, f: F) -> Self
    where
        A: DeserializeOwned + JsonSchema + 'static,
        F: Fn(Services, A) -> R + Send + Sync + 'static,
        R: Future<Output = laravel::Result<Response>> + Send + 'static,
    {
        let appel = move |services: Services, arguments| -> Retour {
            match serde_json::from_value::<A>(Value::Object(arguments)) {
                Ok(arguments) => {
                    let reponse = f(services, arguments);
                    Box::pin(async move { lire(reponse.await).await })
                }
                Err(e) => Box::pin(async move { Err(format!("arguments refusés : {e}")) }),
            }
        };
        Self { nom, portee, description, schema: schema_for_type::<A>, appel: Box::new(appel) }
    }

    pub fn appeler(&self, services: Services, arguments: JsonObject) -> Retour {
        (self.appel)(services, arguments)
    }

    pub fn fiche(&self) -> Tool {
        let lecture = self.portee.ends_with(":lecture");
        let mentions = ToolAnnotations::new().read_only(lecture).destructive(!lecture).idempotent(lecture);
        Tool::new(self.nom, self.description, (self.schema)()).with_annotations(mentions)
    }
}

/// Le corps JSON d'une réponse, ou la phrase de son refus.
async fn lire(reponse: laravel::Result<Response>) -> Result<Value, String> {
    let interne = |erreur: laravel::Error| {
        laravel::report(erreur);
        "erreur interne du serveur : voir son journal".to_owned()
    };
    let reponse = match reponse {
        Ok(reponse) => reponse.into_http(),
        Err(erreur) if erreur.status().is_client_error() => return Err(erreur.to_string()),
        Err(erreur) => return Err(interne(erreur)),
    };
    let statut = reponse.status();
    let octets = body::to_bytes(reponse.into_body(), usize::MAX).await.map_err(|e| interne(e.into()))?;
    let corps: Value = serde_json::from_slice(&octets).map_err(|e| interne(e.into()))?;
    if statut.is_success() {
        return Ok(corps);
    }
    Err(corps["error"].as_str().map_or_else(|| format!("refusé ({statut})"), str::to_owned))
}

/// La requête qu'un client HTTP aurait envoyée. Un argument nul vaut un argument absent.
async fn requete(corps: Value) -> laravel::Result<Request> {
    let mut corps = corps;
    if let Some(champs) = corps.as_object_mut() {
        champs.retain(|cle, valeur| cle != "machine" && !valeur.is_null());
    }
    let requete = http::Request::post("/")
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(Body::from(corps.to_string()))?;
    let mut requete = Request::from_http(requete);
    requete.load_input().await?;
    Ok(requete)
}

fn cible(machine: Option<String>) -> Query<Cible> {
    Query(Cible { machine })
}

// --- arguments ------------------------------------------------------------------------------------
//
// Un argument inconnu est refusé : `machine` mal écrit viserait sinon la machine par défaut.

macro_rules! arguments {
    ($(#[$note:meta])* $nom:ident { $($(#[$champ_note:meta])* $champ:ident: $type:ty),* $(,)? }) => {
        $(#[$note])*
        #[derive(Serialize, Deserialize, JsonSchema)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        #[schemars(crate = "schemars")]
        struct $nom { $($(#[$champ_note])* $champ: $type,)* }
    };
}

arguments!(Rien {});
arguments!(Machine {
    /// Identifiant de la machine (m1, m2…) ; celle par défaut s'il manque.
    machine: Option<String>,
});
arguments!(Depuis {
    /// Ne rendre que les lignes qui suivent celle-ci : le `jusqu` d'une lecture précédente.
    depuis: Option<u64>,
});
arguments!(Bac {
    /// Le journal à vider : `machine` ou `apps`.
    source: String,
});
arguments!(Nommage {
    /// Numéro du profil, ou de la recette personnelle avec `kind: "custom"`.
    profile_id: u8,
    /// 10 caractères au plus.
    name: String,
    /// `profile` (par défaut) ou `custom`.
    kind: Option<String>,
    /// Dessin associé ; celui déjà connu s'il manque.
    icon: Option<u8>,
    machine: Option<String>,
});
arguments!(OrdreDesBoissons {
    /// Le profil actif s'il manque.
    profile_id: Option<u8>,
    /// Dans l'ordre d'affichage, 12 au plus. Remplace l'ordre entier.
    beverage_ids: Vec<u8>,
    machine: Option<String>,
});
arguments!(ReglageMachine {
    /// La clé donnée par get_settings.
    cle: String,
    /// Pour un réglage.
    value: Option<i64>,
    /// Pour une option.
    on: Option<bool>,
    machine: Option<String>,
});
arguments!(Boisson {
    beverage_id: u8,
    machine: Option<String>,
});
arguments!(Reglage { id: u8, value: u16 });
arguments!(Preparation {
    /// Avec `profileId`, la boisson à préparer ; sinon donner `recipeId`.
    beverage_id: Option<u8>,
    profile_id: Option<u8>,
    /// Une recette de list_recipes, à la place de `beverageId`.
    recipe_id: Option<String>,
    /// Réglages à changer, dans les bornes de list_beverages.
    params: Option<Vec<Reglage>>,
    machine: Option<String>,
});
arguments!(RecetteAEcrire {
    /// Choisi par l'appelant ; reprendre celui d'une recette existante la remplace.
    id: String,
    name: String,
    beverage_id: u8,
    profile_id: u8,
    params: Vec<Reglage>,
    machine: Option<String>,
});
arguments!(Affinage {
    grinder: i64,
    temperature: i64,
    aroma: i64,
    /// Temps d'écoulement de l'espresso, en secondes (0 à 120).
    flow_time: f64,
    /// Réponse sur la crema : 1, 2 ou 3.
    crema: i64,
    /// Réponse sur le goût : 1, 2 ou 3.
    taste: i64,
});
arguments!(GrainNeuf {
    /// 1 : arabica ; 2 : arabica et robusta.
    melange: i64,
    /// De 1 (claire) à 4 (très foncée).
    torrefaction: i64,
});
arguments!(NouvelleFiche {
    name: String,
    grinder: i64,
    temperature: i64,
    aroma: i64,
    /// Torréfaction, de 1 à 4.
    roast: Option<i64>,
    machine: Option<String>,
});
arguments!(FicheAChanger {
    id: String,
    name: Option<String>,
    grinder: Option<i64>,
    temperature: Option<i64>,
    aroma: Option<i64>,
    /// Torréfaction, de 1 à 4.
    roast: Option<i64>,
    machine: Option<String>,
});
arguments!(FicheDesignee {
    id: String,
    machine: Option<String>,
});
arguments!(Plage {
    /// Premier profil ; 0 par défaut.
    from: Option<i64>,
    /// Dernier profil ; 5 par défaut.
    to: Option<i64>,
    machine: Option<String>,
});
arguments!(ProfilDeGrain {
    index: i64,
    /// Obligatoire : un nom oublié effacerait celui de la machine.
    name: String,
    grinder: i64,
    temperature: i64,
    aroma: i64,
    /// Faux supprime le profil de la machine.
    visible: Option<bool>,
    machine: Option<String>,
});

// --- catalogue ------------------------------------------------------------------------------------

/// Les noms et les descriptions sont ceux de la version Node.js : ses clients n'ont rien à changer.
pub static OUTILS: LazyLock<Vec<Outil>> = LazyLock::new(|| {
    vec![
        Outil::new(
            "get_status",
            "statut:lecture",
            "État courant de la machine (statut d'un coup d'œil), sa file de demandes, et les autres machines connues.",
            async |s: Services, a: Machine| Ok(statut(&s.runtime, a.machine.as_deref())),
        ),
        Outil::new(
            "list_machines",
            "statut:lecture",
            "Liste des machines connues du serveur, avec leur identifiant (mN).",
            async |s: Services, Rien {}| {
                let vues = s.runtime.vue().machines;
                Ok(rendre(json!({ "machines": vues.iter().map(resume).collect::<Vec<_>>() })))
            },
        ),
        Outil::new(
            "get_machine",
            "statut:lecture",
            "Fiche d'une machine précise : numéro de série, liaison, et ce qui l'empêche s'il y a lieu.",
            async |s: Services, a: Machine| Ok(fiche_machine(&s.runtime, a.machine.as_deref())),
        ),
        Outil::new(
            "get_system",
            "statut:lecture",
            "Fiche technique de la machine et du serveur. Interroge l'adresse de la machine, sans rien lui demander.",
            |s: Services, a: Machine| systeme::show(s.runtime, s.base, s.parc, cible(a.machine)),
        ),
        Outil::new(
            "get_stats",
            "statut:lecture",
            "Compteurs et statistiques brutes de la machine, tels que lus la dernière fois.",
            |s: Services, a: Machine| statistiques::index(s.runtime, s.base, cible(a.machine)),
        ),
        Outil::new(
            "get_journal",
            "journal:lecture",
            "Fenêtre du journal (déjà survenu, jamais un flux) — utiliser `depuis` pour ne récupérer que la suite \
             d'une lecture précédente.",
            async |s: Services, a: Depuis| {
                let depuis = systeme::Depuis { depuis: a.depuis.map(|d| d.to_string()) };
                Ok(systeme::journal(s.runtime, Query(depuis)).await)
            },
        ),
        Outil::new(
            "clear_journal",
            "journal:action",
            "Vide le journal (machine ou apps). Irréversible.",
            async |s: Services, a: Bac| {
                Ok(systeme::vider_journal(s.runtime, Query(systeme::Bac { source: Some(a.source) })).await)
            },
        ),
        Outil::new(
            "list_beverages",
            "boissons:lecture",
            "Catalogue des boissons du modèle de la machine, avec leurs réglages et leurs bornes connues.",
            |s: Services, a: Machine| lister_boissons(s, a.machine),
        ),
        Outil::new(
            "get_beverage",
            "boissons:lecture",
            "Détail d'une boisson du catalogue par son identifiant.",
            une_boisson,
        ),
        Outil::new(
            "start_beverage",
            "boissons:action",
            "Lance une VRAIE préparation sur la machine physique. Action irréversible une fois envoyée. \
             Refusée tant qu'une préparation est en cours ; stop_beverage l'arrête.",
            async |s: Services, a: Preparation| {
                let mut corps = json!(a);
                corps["action"] = "dispense".into();
                commande::store(s.runtime, s.base, cible(a.machine), requete(corps).await?).await
            },
        ),
        Outil::new(
            "stop_beverage",
            "boissons:action",
            "Arrête la préparation en cours, et annule celle qui n'est pas encore partie. Suivre l'état ensuite : \
             l'arrêt n'est confirmé que quand la machine se dit au repos.",
            async |s: Services, a: Machine| {
                let corps = requete(json!({ "action": "stop" })).await?;
                commande::store(s.runtime, s.base, cible(a.machine), corps).await
            },
        ),
        Outil::new(
            "list_profiles",
            "profils:lecture",
            "Profils de la machine (noms, favoris).",
            |s: Services, a: Machine| boissons::profils(s.runtime, s.base, cible(a.machine)),
        ),
        Outil::new(
            "rename_profile",
            "profils:action",
            "Renomme un profil (ou une recette perso avec kind:\"custom\") de la machine. Écriture persistante, \
             relecture automatique.",
            async |s: Services, a: Nommage| {
                let mut corps = json!(a);
                corps["index"] = a.profile_id.into();
                profils::nommer(s.runtime, s.base, cible(a.machine), requete(corps).await?).await
            },
        ),
        Outil::new(
            "set_favorite_profile",
            "profils:action",
            "Définit l'ordre des boissons d'un profil (12 au plus). Écriture persistante.",
            async |s: Services, a: OrdreDesBoissons| {
                let corps = requete(json!(a)).await?;
                profils::favoris(s.runtime, s.base, cible(a.machine), corps).await
            },
        ),
        Outil::new(
            "get_settings",
            "reglages:lecture",
            "Réglages de la machine (dureté d'eau, arrêt automatique…), tels que lus la dernière fois.",
            |s: Services, a: Machine| reglages::index(s.runtime, s.base, cible(a.machine)),
        ),
        Outil::new(
            "write_settings",
            "reglages:action",
            "Écrit un réglage de la machine : `cle` et `value` pour une valeur, `cle` et `on` pour une option. \
             Écriture persistante.",
            async |s: Services, a: ReglageMachine| {
                let corps = requete(json!(a)).await?;
                reglages::ecrire(s.runtime, s.base, cible(a.machine), corps).await
            },
        ),
        Outil::new(
            "get_bean_adapt",
            "grains:lecture",
            "Lecture du Bean System (configurations de grains de la machine).",
            |s: Services, a: Machine| grains::index(s.runtime, s.base, cible(a.machine)),
        ),
        Outil::new(
            "list_bean_presets",
            "grains:lecture",
            "Presets de grain mémorisés côté serveur.",
            |s: Services, a: Machine| grains::fiches(s.runtime, s.base, cible(a.machine)),
        ),
        Outil::new(
            "bean_adapt_simulate",
            "grains:lecture",
            "Simule la règle d'affinage sans toucher la machine : réglages actuels (grinder/temperature/aroma) et \
             réponses du questionnaire (flowTime/crema/taste).",
            async |_: Services, a: Affinage| Ok(grains::simuler(requete(json!(a)).await?).await),
        ),
        Outil::new(
            "bean_adapt_creation_rule",
            "grains:lecture",
            "Règle de création d'un nouveau grain, table figée De'Longhi : mélange (1 arabica, 2 arabica+robusta) × \
             torréfaction (1 claire … 4 très foncée).",
            async |_: Services, a: GrainNeuf| Ok(grains::composer(requete(json!(a)).await?).await),
        ),
        Outil::new(
            "create_bean_preset",
            "grains:action",
            "Crée un preset de grain côté serveur (bibliothèque locale, rien n'est envoyé à la machine).",
            async |s: Services, a: NouvelleFiche| {
                let corps = requete(json!(a)).await?;
                grains::memoriser(s.runtime, s.base, cible(a.machine), corps).await
            },
        ),
        Outil::new(
            "update_bean_preset",
            "grains:action",
            "Met à jour (partiellement) un preset de grain existant : un champ omis garde sa valeur.",
            changer_fiche,
        ),
        Outil::new(
            "delete_bean_preset",
            "grains:action",
            "Supprime un preset de grain. Irréversible.",
            |s: Services, a: FicheDesignee| {
                let designation = grains::Designation { machine: a.machine, id: Some(a.id), index: None };
                grains::oublier(s.runtime, s.base, Query(designation))
            },
        ),
        Outil::new(
            "bean_adapt_scan",
            "grains:action",
            "Lance un balayage Bean Adapt (0xBA) sur la machine physique, index `from`–`to` (0–5 par défaut).",
            async |s: Services, a: Plage| {
                let corps = requete(json!(a)).await?;
                Ok(grains::balayer(s.runtime, cible(a.machine), corps).await)
            },
        ),
        Outil::new(
            "bean_adapt_save",
            "grains:action",
            "Sauvegarde un réglage Bean Adapt calculé dans un emplacement de la machine. Écriture persistante.",
            async |s: Services, a: ProfilDeGrain| {
                let corps = requete(json!(a)).await?;
                Ok(grains::ecrire(s.runtime, cible(a.machine), corps).await)
            },
        ),
        Outil::new(
            "list_recipes",
            "recettes:lecture",
            "Recettes locales enregistrées sur le serveur.",
            |s: Services, a: Machine| recettes::index(s.runtime, s.base, cible(a.machine)),
        ),
        Outil::new(
            "write_recipe",
            "recettes:action",
            "Crée ou met à jour une recette locale (bibliothèque du serveur).",
            async |s: Services, a: RecetteAEcrire| {
                let corps = requete(json!(a)).await?;
                recettes::store(s.runtime, s.base, cible(a.machine), corps).await
            },
        ),
    ]
});

fn rendre(corps: Value) -> Response {
    Json(corps).into_response()
}

fn introuvable(message: &str) -> laravel::Result<Response> {
    Ok(erreur(StatusCode::NOT_FOUND, message))
}

fn resume(m: &VueMachine) -> Value {
    json!({
        "id": m.id, "label": m.label, "dsn": m.dsn, "probleme": m.probleme, "ecouteJusqua": m.ecoute_jusqua,
        "sessionDepuis": m.session_depuis, "dernierContact": m.dernier_contact,
    })
}

/// Le journal n'y est pas : il a sa propre portée.
fn statut(runtime: &Runtime, machine: Option<&str>) -> Response {
    let id = match runtime.identifiant(machine) {
        Ok(id) => id,
        Err(refus) => return refuser(&refus),
    };
    let vue = runtime.vue();
    let mut detail = json!(vue.machines.iter().find(|m| m.id == id));
    if let Some(champs) = detail.as_object_mut() {
        champs.remove("journal");
    }
    let autres = vue.machines.iter().map(|m| json!({ "id": m.id, "label": m.label, "current": m.id == id }));
    rendre(json!({
        "maintenant": vue.maintenant, "port": vue.port, "commandes": vue.commandes,
        "machine": detail, "machines": autres.collect::<Vec<_>>(),
    }))
}

fn fiche_machine(runtime: &Runtime, machine: Option<&str>) -> Response {
    match runtime.identifiant(machine) {
        Ok(id) => rendre(json!(runtime.vue().machines.iter().find(|m| m.id == id).map(resume))),
        Err(refus) => refuser(&refus),
    }
}

fn lister_boissons(s: Services, machine: Option<String>) -> impl Future<Output = laravel::Result<Response>> + Send {
    boissons::index(s.runtime, s.base, cible(machine), Query(boissons::Profil { profile: None }))
}

async fn une_boisson(s: Services, a: Boisson) -> laravel::Result<Response> {
    let toutes = match lire(lister_boissons(s, a.machine).await).await {
        Ok(toutes) => toutes,
        Err(refus) => return introuvable(&refus),
    };
    let cherchee = toutes["beverages"].as_array().into_iter().flatten().find(|b| b["id"] == a.beverage_id);
    match cherchee {
        Some(boisson) => Ok(rendre(boisson.clone())),
        None => introuvable(&format!(
            "boisson {} inconnue sur {}",
            a.beverage_id,
            toutes["model"]["type"].as_str().unwrap_or_default()
        )),
    }
}

async fn changer_fiche(s: Services, a: FicheAChanger) -> laravel::Result<Response> {
    let connues = grains::fiches(s.runtime.clone(), s.base.clone(), cible(a.machine.clone())).await;
    let connues = match lire(connues).await {
        Ok(connues) => connues,
        Err(refus) => return introuvable(&refus),
    };
    // Un identifiant inconnu créerait une configuration au lieu d'en changer une.
    let Some(actuelle) = connues["presets"].as_array().into_iter().flatten().find(|f| f["id"] == *a.id) else {
        return introuvable(&format!("configuration « {} » inconnue", a.id));
    };
    let mut corps = json!(a);
    for champ in ["name", "grinder", "temperature", "aroma", "roast"] {
        if corps[champ].is_null() {
            corps[champ] = actuelle[champ].clone();
        }
    }
    grains::memoriser(s.runtime, s.base, cible(a.machine), requete(corps).await?).await
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::OUTILS;
    use crate::jetons::portee_valide;

    #[test]
    fn chaque_outil_a_un_nom_unique_et_une_portee_qu_un_jeton_peut_porter() {
        assert_eq!(OUTILS.iter().map(|o| o.nom).collect::<BTreeSet<_>>().len(), OUTILS.len());
        for outil in OUTILS.iter() {
            assert!(portee_valide(outil.portee), "{} : {}", outil.nom, outil.portee);
            let schema = serde_json::json!(outil.fiche().input_schema);
            assert_eq!((&schema["type"], &schema["additionalProperties"]), (&"object".into(), &false.into()));
        }
    }
}
