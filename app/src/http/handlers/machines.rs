//! La liste des machines : les ajouter, les nommer, les retirer, choisir celle par défaut.
//!
//! Hors de tout `?machine=` : c'est ici qu'on répare un identifiant qui n'existe plus.

use coffeelink_runtime::{Runtime, Sonde};
use coffeelink_store::Base;
use laravel::http::{IntoResponse, StatusCode};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;
use serde_json::{Value, json};

use super::liaison::{ADRESSE_INVALIDE, SESSION, decrire, est_un_hote, sonder};
use super::{erreur, inconnue, maintenant};
use crate::parc::{PAR_DEFAUT, Parc};

const NOM_MAX: usize = 60;

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Machines", props! { vue => runtime.vue() })
}

/// La base et la liste des machines, dans un fil où Diesel peut bloquer.
pub(super) async fn en_base<T: Send + 'static>(
    parc: &Inject<Parc>,
    runtime: &Runtime,
    base: &Inject<Base>,
    f: impl FnOnce(&Parc, &Runtime, &Base) -> coffeelink_store::Result<T> + Send + 'static,
) -> laravel::Result<T> {
    let (parc, runtime, base) = (parc.clone(), runtime.clone(), base.clone());
    Ok(task::spawn_blocking(move || f(&parc, &runtime, &base)).await??)
}

/// Les résumés, et l'identifiant de la machine par défaut.
fn liste(parc: &Parc, runtime: &Runtime, base: &Base) -> coffeelink_store::Result<(Vec<Value>, Option<String>)> {
    let vue = runtime.vue();
    let resumes = parc.resumes(base, &vue)?;
    Ok((resumes, vue.machines.into_iter().next().map(|m| m.id)))
}

fn trouver(machines: &[Value], id: &str) -> Value {
    machines.iter().find(|m| m["id"] == id).cloned().unwrap_or_default()
}

pub async fn index(runtime: Inject<Runtime>, base: Inject<Base>, parc: Inject<Parc>) -> laravel::Result<Json<Value>> {
    let (machines, defaut) = en_base(&parc, &runtime, &base, liste).await?;
    let (ip, port) = parc.serveur();
    Ok(Json(json!({
        "defaultId": defaut,
        "machines": machines,
        "server": { "ip": ip, "port": port, "problem": runtime.probleme_serveur() },
        // Les constantes de l'application officielle sont compilées dans le serveur : rien ne manque.
        "discovery": { "missingConfig": [] },
    })))
}

/// Un nom vide n'est pas une erreur : la machine reprend celui de son modèle.
fn nom(valeur: &Value) -> Option<String> {
    let nom: String = valeur.as_str()?.trim().chars().take(NOM_MAX).collect();
    (!nom.is_empty()).then_some(nom)
}

pub async fn store(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    request: Request,
) -> laravel::Result<Response> {
    let corps: Value = request.json()?;
    let nom = nom(&corps["label"]);
    let ip = corps["ip"].as_str().unwrap_or_default().trim().to_owned();
    if !ip.is_empty() && !est_un_hote(&ip) {
        return Ok(erreur(StatusCode::BAD_REQUEST, ADRESSE_INVALIDE));
    }
    let adresse = (!ip.is_empty()).then_some(ip);
    let avec_adresse = adresse.is_some();
    // L'identifiant est attribué par la base, jamais fourni par la demande.
    let id = en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        parc.modifier(runtime, base, || {
            let at = maintenant();
            let machine = base.creer_machine(nom.as_deref(), at)?;
            if let Some(ip) = adresse {
                base.machine(&machine.id).definir_meta("machineIp", &json!({ "value": ip, "at": at }), at)?;
            }
            Ok(machine.id)
        })
    })
    .await?;
    runtime.noter(&id, "machine", "ajoutée");
    let sonde: Option<Sonde> = if avec_adresse { sonder(&parc, &runtime, &base, &id).await? } else { None };
    let (machines, _) = en_base(&parc, &runtime, &base, liste).await?;
    Ok(Json(json!({ "ok": true, "machine": trouver(&machines, &id), "probe": sonde.as_ref().map(decrire) }))
        .into_response())
}

pub async fn update(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let Ok(id) = runtime.identifiant(Some(&id)) else { return Ok(inconnue(&id)) };
    let corps: Value = request.json()?;
    let (cible, nouveau) = (id.clone(), corps.get("label").map(nom));
    let par_defaut = corps["makeDefault"] == true;
    en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        parc.modifier(runtime, base, || {
            if let Some(nom) = nouveau {
                base.renommer_machine(&cible, nom.as_deref())?;
            }
            if par_defaut {
                base.definir_reglage(PAR_DEFAUT, &json!(cible), maintenant())?;
            }
            Ok(())
        })
    })
    .await?;
    let (machines, defaut) = en_base(&parc, &runtime, &base, liste).await?;
    Ok(Json(json!({ "ok": true, "machine": trouver(&machines, &id), "defaultId": defaut })).into_response())
}

/// Ce qu'il est advenu d'une machine qu'on retire.
enum Retrait {
    Inconnue,
    Supprimee,
    /// La dernière ne quitte pas la liste : elle y reste, vide.
    Videe(Value),
}

pub async fn destroy(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    Params(id): Params<String>,
) -> laravel::Result<Response> {
    let cible = id.clone();
    let retrait = en_base(&parc, &runtime, &base, move |parc, runtime, base| {
        parc.modifier(runtime, base, || retirer(parc, runtime, base, &cible))
    })
    .await?;
    let (machines, defaut) = en_base(&parc, &runtime, &base, liste).await?;
    Ok(match retrait {
        Retrait::Inconnue => inconnue(&id),
        Retrait::Supprimee => {
            Json(json!({ "removed": true, "defaultId": defaut, "machines": machines })).into_response()
        }
        Retrait::Videe(mut compte_rendu) => {
            let impose = parc.impose(&id);
            let imposes = [(impose.ip, "ip"), (impose.cle_lan, "lanKey"), (impose.dsn, "dsn")];
            compte_rendu["envRestored"] = imposes.iter().filter(|(oui, _)| *oui).map(|(_, nom)| *nom).collect();
            compte_rendu["machine"] = trouver(&machines, &id);
            compte_rendu["defaultId"] = json!(defaut);
            compte_rendu["machines"] = json!(machines);
            Json(compte_rendu).into_response()
        }
    })
}

/// Le runtime la lâche d'abord : rien ne doit plus partir vers elle ni en revenir pendant qu'on efface.
fn retirer(parc: &Parc, runtime: &Runtime, base: &Base, id: &str) -> coffeelink_store::Result<Retrait> {
    if !runtime.retirer(id) {
        return Ok(Retrait::Inconnue);
    }
    let at = maintenant();
    if base.reglage::<String>(PAR_DEFAUT)?.as_deref() == Some(id) {
        base.effacer_reglage(PAR_DEFAUT)?;
    }
    if base.machines()?.len() > 1 {
        base.supprimer_machine(id, at)?;
        return Ok(Retrait::Supprimee);
    }
    let effacees = base.machine(id).reinitialiser()?;
    // Ce qu'elle avait déposé et qui attend encore d'être rangé ne doit pas revenir.
    parc.noter_videe(id, at);
    base.renommer_machine(id, None)?;
    // « Tout effacer » vaut aussi pour la session du compte, qui ne servait plus qu'à elle.
    let session = base.reglage::<Value>(SESSION)?.is_some();
    base.effacer_reglage(SESSION)?;
    Ok(Retrait::Videe(json!({
        "removed": false,
        "reset": true,
        "cloudSessionForgotten": session,
        "cleared": {
            "props": effacees.proprietes,
            "stats": effacees.statistiques,
            "beanSystems": effacees.profils,
            "recipes": effacees.recettes,
            "beanImages": effacees.images,
        },
    })))
}
