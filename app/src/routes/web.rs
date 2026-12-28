use laravel::prelude::*;

use crate::http::handlers::{boissons, etat, grains, statistiques, systeme};

pub fn routes(route: &mut Router) {
    route.get("/", etat::page);
    route.get("/boissons", boissons::page);
    route.get("/grains", grains::page);
    route.get("/statistiques", statistiques::page);
    route.get("/systeme", systeme::page);
    route.fallback(async || laravel::abort(404));
}
