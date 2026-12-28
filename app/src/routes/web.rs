use laravel::prelude::*;

use crate::http::handlers::etat;

pub fn routes(route: &mut Router) {
    route.get("/", etat::page);
    route.fallback(async || laravel::abort(404));
}
