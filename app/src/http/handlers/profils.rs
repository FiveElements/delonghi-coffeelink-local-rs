//! Les écritures dans les profils et les emplacements de la machine. Toutes sont persistantes.
//!
//! La machine n'accuse rien : chaque écriture est suivie d'une relecture, qui dira ce qu'elle a gardé.

use coffeelink_core::boisson::{self, Refus as RefusBoisson};
use coffeelink_core::ecam::{Generation, hexa};
use coffeelink_core::profils::{self as protocole, Famille};
use coffeelink_core::recettes::ordres;
use coffeelink_runtime::Runtime;
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Value, json};

use super::boissons::rendre;
use super::commande::{Parametre, reglages};
use super::{Cible, charger, erreur, refuser};
use crate::boissons::Lu;
use crate::profils;

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Profils", props! { vue => runtime.vue() })
}

pub(super) fn mal_forme(message: &impl ToString) -> Response {
    erreur(StatusCode::BAD_REQUEST, &message.to_string())
}

/// Il manque une lecture de la machine, et l'interface peut la proposer.
pub(super) fn a_lire(message: &impl ToString) -> Response {
    (StatusCode::CONFLICT, Json(json!({ "error": message.to_string(), "needsRead": true }))).into_response()
}

/// Rien ne s'écrit d'après le catalogue d'un autre modèle.
pub(super) fn modele_connu(lu: &Lu) -> Result<(), Response> {
    if lu.catalogue.repli {
        return Err(a_lire(&"modèle de la machine inconnu : le lire d'abord, avec les boissons ou les réglages"));
    }
    Ok(())
}

fn pas_une_striker(runtime: &Runtime, machine: Option<&str>) -> Result<(), Response> {
    match runtime.generation(machine) {
        Ok(Generation::Classic) => Ok(()),
        Ok(Generation::Striker) => Err(mal_forme(&"écriture de noms non prise en charge sur une machine Striker")),
        Err(refus) => Err(refuser(&refus)),
    }
}

fn profil_valide(lu: &Lu, profil: u8) -> Result<(), Response> {
    if (1..=lu.profils()).contains(&profil) {
        return Ok(());
    }
    Err(mal_forme(&format!("profil {profil} invalide (ce modèle en a {})", lu.profils())))
}

/// Demande la relecture, et rend l'identifiant de sa tâche. Sans elle, l'écriture reste acceptée.
fn relire(runtime: &Runtime, machine: Option<&str>, libelle: &str, proprietes: &[String]) -> Option<String> {
    runtime.lire_proprietes(machine, libelle, proprietes).ok().map(|enfilee| enfilee.id)
}

#[laravel::input]
struct Nommage {
    /// `profile` (par défaut) ou `custom`.
    kind: Option<String>,
    index: u8,
    name: Option<String>,
    icon: Option<u8>,
}

pub async fn nommer(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: Nommage = request.json()?;
    let machine = cible.machine.as_deref();
    let lu = charger(&runtime, base, machine).await?;
    Ok(lu.and_then(|lu| ecrire_nom(&runtime, machine, &lu, &demande)).unwrap_or_else(|refus| refus))
}

fn ecrire_nom(runtime: &Runtime, machine: Option<&str>, lu: &Lu, demande: &Nommage) -> Result<Response, Response> {
    modele_connu(lu)?;
    pas_une_striker(runtime, machine)?;
    let index = demande.index;
    let (famille, genre, quoi, max) = match demande.kind.as_deref() {
        None | Some("profile") => (Famille::Profils, "profile", "le profil", lu.profils()),
        Some("custom") => (Famille::Recettes, "custom", "la recette perso", lu.catalogue.modele.n_custom_recipes),
        Some(_) => return Err(mal_forme(&"kind : profile ou custom attendu")),
    };
    if !(1..=max).contains(&index) {
        return Err(mal_forme(&format!("index {index} invalide (1–{max})")));
    }
    if lu.catalogue.modele.autres.get("profileNamesCustomizable") == Some(&Value::Bool(false)) {
        return Err(mal_forme(&"ce modèle ne laisse pas renommer"));
    }
    let nom = demande.name.as_deref().unwrap_or_default();
    let icone = demande.icon.or_else(|| profils::icone(lu, famille, index));
    let icone = icone.ok_or_else(|| a_lire(&"icône inconnue : lire d'abord les noms, ou fournir `icon`"))?;
    let trame = protocole::nommer(famille, index, nom, icone).map_err(|refus| mal_forme(&refus))?;
    let libelle = format!("Renommer {quoi} {index} en « {nom} »");
    let enfilee = runtime.ecrire(machine, &libelle, &[(&libelle, &trame)]);
    let propriete = famille.propriete(index);
    let relecture =
        enfilee.as_ref().ok().and_then(|_| relire(runtime, machine, "Relecture des noms", &[propriete.into()]));
    Ok(rendre(
        enfilee,
        json!({
            "sent": true, "kind": genre, "index": index, "name": nom, "icon": icone, "frameHex": hexa(&trame),
            "reread": propriete, "rereadTaskId": relecture,
        }),
    ))
}

#[laravel::input]
#[serde(rename_all = "camelCase")]
struct Favoris {
    profile_id: Option<u8>,
    beverage_ids: Vec<u8>,
}

pub async fn favoris(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    Query(cible): Query<Cible>,
    request: Request,
) -> laravel::Result<Response> {
    let demande: Favoris = request.json()?;
    let machine = cible.machine.as_deref();
    let lu = charger(&runtime, base, machine).await?;
    Ok(lu.and_then(|lu| ecrire_favoris(&runtime, machine, &lu, &demande)).unwrap_or_else(|refus| refus))
}

fn ecrire_favoris(runtime: &Runtime, machine: Option<&str>, lu: &Lu, demande: &Favoris) -> Result<Response, Response> {
    modele_connu(lu)?;
    let profil = demande.profile_id.unwrap_or_else(|| lu.profil_actif());
    profil_valide(lu, profil)?;
    let ordre = &demande.beverage_ids;
    if ordre.iter().all(|&id| id == 0) {
        return Err(mal_forme(&"aucune boisson : l'ordre du profil serait effacé"));
    }
    for (i, &id) in ordre.iter().enumerate().filter(|(_, id)| **id != 0) {
        if lu.catalogue.boisson(id).is_none() {
            return Err(mal_forme(&format!("boisson {id} inconnue sur {}", lu.catalogue.modele.r#type)));
        }
        if ordre[..i].contains(&id) {
            return Err(mal_forme(&format!("boisson {id} donnée deux fois")));
        }
    }
    let trame = protocole::favoris(profil, ordre).map_err(|refus| mal_forme(&refus))?;
    let libelle = format!("Ordre des boissons, profil {profil}");
    let enfilee = runtime.ecrire(machine, &libelle, &[(&libelle, &trame)]);
    if enfilee.is_ok() {
        relire(runtime, machine, &format!("Relecture de l'ordre, profil {profil}"), &ordres(profil)[..1]);
    }
    let corps = json!({ "sent": true, "profileId": profil, "beverageIds": ordre, "frameHex": hexa(&trame) });
    Ok(rendre(enfilee, corps))
}

/// Remplace la recette d'une boisson dans un profil.
pub(super) async fn enregistrer(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    boisson: Option<u8>,
    profil: Option<u8>,
    params: Vec<Parametre>,
) -> laravel::Result<Response> {
    let lu = match charger(runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let sommes: Option<Value> = match runtime.identifiant(machine) {
        Ok(id) => task::spawn_blocking(move || base.machine(id).meta("checksums")).await??,
        Err(refus) => return Ok(refuser(&refus)),
    };
    let ecrire = || {
        modele_connu(&lu)?;
        let (Some(id), Some(profil)) = (boisson, profil) else {
            return Err(mal_forme(&"beverageId et profileId sont attendus"));
        };
        let boisson = lu.catalogue.boisson(id);
        let boisson =
            boisson.ok_or_else(|| mal_forme(&format!("boisson {id} inconnue sur {}", lu.catalogue.modele.r#type)))?;
        profil_valide(&lu, profil)?;
        let reglages = reglages(&params);
        if reglages.is_empty() {
            return Err(mal_forme(&"aucun paramètre à enregistrer"));
        }
        lu.verifier(boisson, profil, &reglages).map_err(|refus| rejeter(&refus))?;
        let trame = boisson::enregistrer(id, profil, &reglages).map_err(|refus| mal_forme(&refus))?;
        let libelle = format!("Enregistrer {} dans le profil {profil}", lu.nom(boisson));
        let enfilee = runtime.ecrire(machine, &libelle, &[(&libelle, &trame)]);
        if let (Ok(_), Some(propriete)) = (&enfilee, boisson.propriete_valeurs(profil)) {
            relire(runtime, machine, &format!("Relecture de {}, profil {profil}", lu.nom(boisson)), &[propriete]);
        }
        let avant = sommes.as_ref().map(|s| s["profiles"][profil.to_string()].clone());
        Ok(rendre(enfilee, json!({ "program": libelle, "frameHex": hexa(&trame), "checksumBefore": avant })))
    };
    Ok(ecrire().unwrap_or_else(|refus| refus))
}

fn rejeter(refus: &RefusBoisson) -> Response {
    if *refus == RefusBoisson::BornesInconnues { a_lire(refus) } else { mal_forme(refus) }
}

/// Écrit une recette d'ici dans un emplacement : ses réglages, puis son nom et son dessin.
pub(super) async fn transferer(
    runtime: &Runtime,
    base: Inject<Base>,
    machine: Option<&str>,
    demande: &super::commande::Demande,
) -> laravel::Result<Response> {
    let (recette, numero, profil) = (demande.recipe_id.as_deref(), demande.slot, demande.profile_id);
    let lu = match charger(runtime, base.clone(), machine).await? {
        Ok(lu) => lu,
        Err(refus) => return Ok(refus),
    };
    let recettes = super::recettes::lister(runtime, base, machine).await?;
    let Some(recette) = recettes.into_iter().find(|r| Some(r.id.as_str()) == recette) else {
        return Ok(erreur(StatusCode::NOT_FOUND, "recette inconnue"));
    };
    if let Some(refus) = super::recettes::changee(&recette, demande.recipe_updated_at) {
        return Ok(refus);
    }
    let ecrire = || {
        modele_connu(&lu)?;
        pas_une_striker(runtime, machine)?;
        let modele = &lu.catalogue.modele.r#type;
        let (Some(numero), Some(cible)) = (numero, numero.and_then(|n| profils::emplacement(&lu, n))) else {
            return Err(mal_forme(&format!("emplacement perso inconnu sur {modele}")));
        };
        let contenu = super::recettes::contenu(&recette);
        let (_, sien, reglages) = contenu.ok_or_else(|| mal_forme(&"recette illisible : la modifier d'abord"))?;
        let profil = profil.unwrap_or(sien);
        profil_valide(&lu, profil)?;
        let plan = profils::transferer(&lu, cible, profil, &reglages).map_err(|refus| {
            let a_lire = refus.cle == "boundsNotRead";
            let corps = json!({ "error": refus.message, "raison": refus.cle, "needsRead": a_lire });
            (StatusCode::CONFLICT, Json(corps)).into_response()
        })?;
        let nom = recette.data.get("name").and_then(Value::as_str).unwrap_or_default().trim();
        let choisie = recette.data.get("icon").and_then(Value::as_u64).and_then(|i| u8::try_from(i).ok());
        let icone = choisie.or_else(|| profils::icone(&lu, Famille::Recettes, numero)).ok_or_else(|| {
            let error = "aucun dessin connu pour cette recette ni pour l'emplacement : lire d'abord les noms";
            (StatusCode::CONFLICT, Json(json!({ "error": error, "needsIcon": true, "needsRead": true })))
                .into_response()
        })?;
        let trame_nom = protocole::nommer(Famille::Recettes, numero, nom, icone).map_err(|refus| mal_forme(&refus))?;
        let trame = boisson::enregistrer(cible.id, profil, &plan.reglages).map_err(|refus| mal_forme(&refus))?;
        let libelle = format!("Transférer « {nom} » dans l'emplacement perso {numero} (profil {profil})");
        let etapes: [(&str, &[u8]); 2] = [("Réglages de l'emplacement", &trame), ("Nom et dessin", &trame_nom)];
        let enfilee = runtime.ecrire(machine, &libelle, &etapes);
        let relue = Famille::Recettes.propriete(numero);
        let relecture = enfilee.as_ref().ok().and_then(|_| {
            let proprietes: Vec<_> = cible.propriete_valeurs(profil).into_iter().chain([relue.to_owned()]).collect();
            relire(runtime, machine, &format!("Relecture de l'emplacement perso {numero}"), &proprietes)
        });
        Ok(rendre(
            enfilee,
            json!({
                "sent": true, "slot": numero, "target": cible.id, "name": nom, "icon": icone, "profileId": profil,
                "plan": { "params": plan.reglages, "retires": plan.retires, "absents": plan.absents },
                "reread": relue, "rereadTaskId": relecture,
            }),
        ))
    };
    Ok(ecrire().unwrap_or_else(|refus| refus))
}
