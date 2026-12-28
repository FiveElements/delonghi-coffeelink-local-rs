use laravel::prelude::*;

use crate::http::handlers::{boissons, commande, ecoute, etat, recettes, statistiques};

pub fn routes(route: &mut Router) {
    route.get("/status", etat::show);
    route.get("/events", etat::flux);
    route.post("/ecoute", ecoute::store);
    route.delete("/ecoute", ecoute::destroy);
    route.get("/stats", statistiques::index);
    route.post("/stats", statistiques::store);
    route.post("/command", commande::store);
    route.get("/beverages", boissons::index);
    route.post("/beverages/import", boissons::lire);
    route.get("/profiles", boissons::profils);
    route.post("/profiles/import", boissons::lire_profils);
    route.get("/model", boissons::modele);
    route.post("/model", boissons::lire_modele);
    route.post("/readall", boissons::tout_lire);
    route.get("/recipes", recettes::index);
    route.post("/recipes", recettes::store);
    route.delete("/recipes", recettes::destroy);
}
