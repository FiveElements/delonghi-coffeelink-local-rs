use std::sync::mpsc;

use coffeelink_runtime::Runtime;
use coffeelink_store::Base;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrustHosts;
use laravel::prelude::*;
use laravel::{Application, inertia};

use crate::config::coffeelink::Coffeelink;
use crate::http::middleware::{HandleInertiaRequests, garde_navigateur};
use crate::{enregistrement, routes};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_services(|app| {
            app.singleton(async |app| Ok(Base::ouvrir(&app.config().section::<Coffeelink>().chemin_base())?));
            app.singleton(async |app| {
                let base = app.resolve::<Base>().await?;
                let config = app.config().section::<Coffeelink>();
                let (depot, lectures) = mpsc::channel();
                let runtime = Runtime::new(config.serveur(), config.machines(&base)?, &depot);
                enregistrement::lancer(base, lectures, runtime.temoin())?;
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
}

pub fn create() -> Application {
    configure().create()
}

async fn ouvrir_port_machine(runtime: Inject<Runtime>) -> laravel::Result<()> {
    runtime.demarrer().await?;
    Ok(())
}
