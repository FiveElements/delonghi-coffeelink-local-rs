use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::http::handlers::{ecoute, etat, grains, statistiques};

pub fn routes(route: &mut Router) {
    route.get("/status", etat::show);
    route.get("/events", etat::flux);
    route.post("/ecoute", ecoute::store);
    route.delete("/ecoute", ecoute::destroy);
    route.get("/stats", statistiques::index);
    route.post("/stats", statistiques::store);
    grains(route);
}

fn grains(route: &mut Router) {
    let photo = LimitBody::bytes(grains::CORPS_PHOTO);
    let corps = LimitBody::bytes(grains::CORPS);
    route.get("/beansystem", grains::profils);
    route.post("/beansystem", grains::lire).middleware(corps);
    route.get("/beanadapt", grains::index);
    route.post("/beanadapt/scan", grains::balayer).middleware(corps);
    route.post("/beanadapt/simulate", grains::simuler).middleware(corps);
    route.post("/beanadapt/creation", grains::composer).middleware(corps);
    route.post("/beanadapt/save", grains::ecrire).middleware(corps);
    route.post("/command", grains::commander).middleware(corps);
    route.get("/beanpresets", grains::fiches);
    route.post("/beanpresets", grains::memoriser).middleware(photo);
    route.delete("/beanpresets", grains::oublier);
    route.get("/beanpresets/image", grains::photo_fiche);
    route.post("/beans/visual", grains::illustrer).middleware(photo);
    route.get("/beans/visual/image", grains::photo_emplacement);
}
