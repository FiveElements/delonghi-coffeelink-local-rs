use laravel::prelude::*;

use crate::http::handlers::{boissons, etat, grains, profils, reglages};

pub fn routes(route: &mut Router) {
    route.get("/", etat::page);
    route.get("/boissons", boissons::page);
    route.get("/grains", grains::page);
    route.get("/profils", profils::page);
    route.get("/reglages", reglages::page);
    route.fallback(async || laravel::abort(404));
}
