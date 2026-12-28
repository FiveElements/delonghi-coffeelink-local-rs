use laravel::prelude::*;

use crate::http::handlers::{boissons, etat, grains, jetons};

pub fn routes(route: &mut Router) {
    route.get("/", etat::page);
    route.get("/boissons", boissons::page);
    route.get("/grains", grains::page);
    route.get("/mcp-tokens", jetons::page);
    route.fallback(async || laravel::abort(404));
}
