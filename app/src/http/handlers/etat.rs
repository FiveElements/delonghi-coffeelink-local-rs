use coffeelink_runtime::{Runtime, Vue};
use laravel::http::sse::{Event, EventStream};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;

/// Au-delà, un nouvel abonné est refusé : chacun tient une connexion ouverte.
const ABONNES_MAX: usize = 32;

pub async fn page(runtime: Inject<Runtime>) -> Page {
    inertia::render("Pilotage", props! { vue => runtime.vue() })
}

pub async fn show(runtime: Inject<Runtime>) -> Json<Vue> {
    Json(runtime.vue())
}

/// Pousse l'état à chaque changement, au plus quatre fois par seconde.
pub async fn flux(runtime: Inject<Runtime>) -> laravel::Result<EventStream> {
    laravel::abort_if(runtime.abonnes() >= ABONNES_MAX, 503)?;
    let mut changements = runtime.abonner();
    let runtime = Runtime::clone(&runtime);
    Ok(EventStream::channel(async move |sender| {
        loop {
            changements.mark_unchanged();
            sender.send(Event::new("etat", Json(runtime.vue()))).await?;
            task::sleep(250.milliseconds()).await;
            if changements.changed().await.is_err() {
                return Ok(());
            }
        }
    })
    .without_end_event())
}
