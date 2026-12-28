use laravel::prelude::*;

use crate::http::handlers::{boissons, etat, grains, jetons, machines, profils, reglages, statistiques, systeme};

pub fn routes(route: &mut Router) {
    route.get("/", etat::page);
    route.get("/boissons", boissons::page);
    route.get("/grains", grains::page);
    route.get("/profils", profils::page);
    route.get("/reglages", reglages::page);
    route.get("/statistiques", statistiques::page);
    route.get("/systeme", systeme::page);
    route.get("/mcp-tokens", jetons::page);
    route.get("/machines", machines::page);
    // L'adresse et la clé se règlent désormais avec le reste de la machine.
    route.redirect("/cle-lan", "/machines");
    route.fallback(async || laravel::abort(404));
}
