use laravel::prelude::*;

use crate::http::handlers::{etat, grains};

pub fn routes(route: &mut Router) {
    route.get("/", etat::page);
    route.get("/grains", grains::page);
    route.fallback(async || laravel::abort(404));
}
