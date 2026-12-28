use laravel::prelude::*;

use crate::http::handlers::{ecoute, etat};

pub fn routes(route: &mut Router) {
    route.get("/status", etat::show);
    route.get("/events", etat::flux);
    route.post("/ecoute", ecoute::store);
    route.delete("/ecoute", ecoute::destroy);
}
