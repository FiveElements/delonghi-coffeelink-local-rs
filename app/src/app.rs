use std::path::Path;
use std::time::Duration;

use coffeelink_runtime::Runtime;
use coffeelink_store::{Base, Erreur, sauvegarder_avant_mise_a_jour};
use laravel::errors::public_message;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrustHosts;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use laravel::{Application, inertia, task};
use serde_json::json;

use crate::cloud::Cloud;
use crate::config::cloud::ReglagesCloud;
use crate::config::coffeelink::Coffeelink;
use crate::enregistrement::Enregistreur;
use crate::http::middleware::{HandleInertiaRequests, garde_navigateur};
use crate::parc::Parc;
use crate::{enregistrement, routes, version};

/// Au-delà, un arrêt n'attend plus les dernières lectures : Docker n'accorde que 10 s en tout.
const DELAI_ARRET: Duration = Duration::from_secs(5);

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_services(|app| {
            app.singleton(async |app| Ok(Parc::new(Coffeelink::clone(app.config().section::<Coffeelink>()))));
            app.singleton(async |app| Ok(Cloud::new(ReglagesCloud::clone(app.config().section::<ReglagesCloud>()))));
            app.singleton(async |app| Ok(ouvrir_base(&app.config().section::<Coffeelink>().chemin_base())?));
            app.singleton(async |_| Ok(Enregistreur::new()));
            app.singleton(async |app| {
                let base = app.resolve::<Base>().await?;
                let config = app.config().section::<Coffeelink>();
                let enregistreur = app.resolve::<Enregistreur>().await?;
                let runtime = Runtime::new(config.serveur(), config.machines(&base)?, enregistreur.depot());
                let (temoin, faible, parc) = (runtime.temoin(), runtime.faible(), app.resolve::<Parc>().await?);
                enregistreur.lancer(move |donnee| {
                    let resultat = match faible.reprendre() {
                        Some(runtime) => parc.ranger(&runtime, &base, donnee),
                        None => enregistrement::ranger(&base, donnee).map(|()| true),
                    };
                    match resultat {
                        Ok(false) => {}
                        Ok(true) => temoin(&donnee.machine, Ok(())),
                        Err(erreur) => temoin(&donnee.machine, Err(erreur.to_string())),
                    }
                })?;
                Ok(runtime)
            });
        })
        .booted(async |app| {
            // Une base illisible ou trop récente doit arrêter le démarrage, pas chaque requête.
            app.resolve::<Runtime>().await?;
            Ok(())
        })
        .with_ticks(|ticks, _| {
            // Un tick ne tourne que dans le serveur, jamais dans une commande ni un test. S'il
            // échoue (port occupé), l'erreur est journalisée et le suivant réessaie.
            ticks.every(5.seconds(), ouvrir_port_machine).name("port-machine").immediately().when(|h| h.is_server());
            // Seul le passage à l'arrêt compte : sans lui, les lectures encore en file seraient perdues.
            ticks.every(1.hours(), vider_lectures).name("enregistrement").when(|h| h.is_server()).run_on_shutdown();
        })
        .with_routing(|routing, _| {
            routing.web(routes::web::routes).api(routes::api::routes).routes(routes::mcp::routes).health("/up");
        })
        .with_middleware(|middleware, _| {
            // `garde_navigateur` contrôle déjà l'hôte, et accepte les adresses IP du réseau local
            // que `TrustHosts` refuserait en production.
            middleware.remove::<TrustHosts>();
            middleware.prepend(garde_navigateur);
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .with_errors(|errors, _| {
            // Les handlers disent `error`, le framework `message` : l'API rend les deux.
            errors.respond(|response, erreur, request| {
                if !request.path().starts_with("/api/") {
                    return response;
                }
                let message = match erreur.downcast_ref() {
                    // Une panne, mais que l'utilisateur doit comprendre. Elle ne cite aucune valeur.
                    Some(illisible @ Erreur::Illisible(_)) => illisible.to_string(),
                    _ => public_message(erreur),
                };
                let mut corps = json!({ "message": message, "error": message });
                if let Some(invalide) = erreur.downcast_ref::<InvalidInput>() {
                    corps["errors"] = json!(invalide);
                }
                response.with_body(Json(corps))
            });
        })
}

pub fn create() -> Application {
    configure().create()
}

/// Une sauvegarde manquée ne prive pas de café : elle se dit, et sera retentée au démarrage suivant.
fn ouvrir_base(chemin: &Path) -> coffeelink_store::Result<Base> {
    match sauvegarder_avant_mise_a_jour(chemin, version::NUMERO) {
        Ok(Some(copie)) => tracing::info!(copie = %copie.display(), "base sauvegardée avant mise à jour"),
        Ok(None) => {}
        Err(erreur) => {
            tracing::error!(%erreur, "base NON sauvegardée avant mise à jour : le serveur démarre sans copie")
        }
    }
    Base::ouvrir(chemin)
}

async fn ouvrir_port_machine(runtime: Inject<Runtime>) -> laravel::Result<()> {
    runtime.demarrer().await?;
    Ok(())
}

async fn vider_lectures(enregistreur: Inject<Enregistreur>) -> laravel::Result<()> {
    if task::spawn_blocking(move || enregistreur.vider(DELAI_ARRET)).await? {
        return Ok(());
    }
    Err(laravel::Error::msg("des lectures de la machine attendent encore d'être enregistrées"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use coffeelink_core::ecam::valeur_datapoint;
    use coffeelink_core::recettes::{SERIE, decoder};
    use coffeelink_runtime::{Contenu, Donnee, Generation, Runtime};
    use coffeelink_store::Base;
    use laravel::testing::prelude::*;
    use serde_json::{Value, json};

    use crate::enregistrement::Enregistreur;
    use crate::parc::Parc;

    /// Un numéro de série fictif, d'un modèle Striker.
    fn serie(at: u64) -> Donnee {
        let valeur = valeur_datapoint(b"\0\0\0\0\0\x00717072FICTIF0000012", 0);
        let lue = decoder(SERIE, &valeur).unwrap().unwrap();
        Donnee { machine: "m1".into(), at, contenu: Contenu::Propriete { nom: SERIE.into(), lue } }
    }

    #[laravel::test(app = crate::testing::create)]
    async fn le_numero_de_serie_lu_regle_la_generation(app: Application) -> laravel::Result<()> {
        app.resolve::<Enregistreur>().await.depot().send(serie(5))?;
        // Ce que fait le serveur en s'arrêtant : ce qui était en file est rangé.
        app.tick("enregistrement").await?;

        let base = app.resolve::<Base>().await;
        let modele: Value = base.machine("m1").meta("model")?.unwrap();
        assert_eq!((&modele["key"], &modele["machineName"]), (&json!("17072"), &json!("D1707212")));
        let (runtime, parc) = (app.resolve::<Runtime>().await, app.resolve::<Parc>().await);
        assert_eq!(parc.liaison(&base, "m1")?.unwrap().generation, Generation::Striker);
        let vue = &runtime.vue().machines[0];
        assert!(vue.journal.iter().any(|l| l.resume.starts_with("génération Striker")), "le runtime l'a su");
        assert_eq!(vue.enregistrements, 1);
        Ok(())
    }

    #[laravel::test(app = crate::testing::create)]
    async fn les_lectures_d_un_appareil_retire_ne_reviennent_pas(app: Application) -> laravel::Result<()> {
        let (base, runtime, parc) =
            (app.resolve::<Base>().await, app.resolve::<Runtime>().await, app.resolve::<Parc>().await);
        app.post("/api/machines").json(json!({})).await.assert_ok();
        let avant = runtime.vue().maintenant;
        for id in ["m2", "m1"] {
            app.delete(format!("/api/machines/{id}")).await.assert_ok();
            assert!(!parc.ranger(&runtime, &base, &Donnee { machine: id.into(), ..serie(avant) })?);
        }
        // Vidée, la dernière reste : elle ne garde rien d'avant, mais sert encore.
        assert_eq!(base.machine("m1").meta::<Value>("model")?, None);
        assert!(parc.ranger(&runtime, &base, &serie(runtime.vue().maintenant + 1))?);
        assert!(base.machine("m1").meta::<Value>("model")?.is_some());
        Ok(())
    }
}
