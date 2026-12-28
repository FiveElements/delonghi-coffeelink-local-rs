use laravel::prelude::*;

use crate::http::handlers::{boissons, etat};

pub fn routes(route: &mut Router) {
    route.get("/", etat::page);
    route.get("/boissons", boissons::page);
    route.fallback(async || laravel::abort(404));
}
