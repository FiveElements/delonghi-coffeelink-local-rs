use laravel::http::middleware::{LimitBody, Timeout};
use laravel::prelude::*;

use crate::http::handlers::{
    boissons, commande, ecoute, etat, grains, jetons, liaison, machines, profils, recettes, reglages, sante,
    statistiques, systeme,
};

pub fn routes(route: &mut Router) {
    route.get("/status", etat::show);
    route.get("/events", etat::flux);
    route.post("/ecoute", ecoute::store);
    route.delete("/ecoute", ecoute::destroy);
    route.get("/stats", statistiques::index);
    route.post("/stats", statistiques::store);
    route.get("/beverages", boissons::index);
    route.post("/beverages/import", boissons::lire);
    route.get("/profiles", boissons::profils);
    route.post("/profiles/import", boissons::lire_profils);
    route.post("/profiles/name", profils::nommer);
    route.post("/profiles/favorites", profils::favoris);
    route.get("/settings", reglages::index);
    route.post("/settings", reglages::lire);
    route.post("/settings/write", reglages::ecrire);
    route.post("/monitormode", reglages::mode);
    route.get("/model", boissons::modele);
    route.post("/model", boissons::lire_modele);
    route.post("/readall", boissons::tout_lire);
    route.get("/recipes", recettes::index);
    route.post("/recipes", recettes::store);
    route.delete("/recipes", recettes::destroy);
    systeme(route);
    route.get("/mcp-tokens", jetons::index);
    route.post("/mcp-tokens", jetons::store);
    route.delete("/mcp-tokens/{id}", jetons::destroy);
    grains(route);
    parc(route);
}

/// Les machines, et ce qu'il faut pour leur parler.
fn parc(route: &mut Router) {
    let corps = LimitBody::bytes(grains::CORPS);
    route.get("/machines", machines::index);
    route.post("/machines", machines::store).middleware(corps);
    route.post("/machines/{id}", machines::update).middleware(corps);
    route.delete("/machines/{id}", machines::destroy);
    route.get("/machine", liaison::adresse);
    route.post("/machine", liaison::definir_adresse).middleware(corps);
    route.delete("/machine", liaison::oublier_adresse);
    route.get("/lankey", liaison::cle);
    // La machine, puis jusqu'à quatre appels au compte de 20 s chacun : les 30 s d'usage le couperaient.
    let long = Timeout::after(2.minutes());
    route.post("/lankey", liaison::decouvrir_cle).middleware(corps).middleware(long);
    route.delete("/lankey", liaison::oublier_cle);
    route.get("/cloudsession", liaison::session);
    route.delete("/cloudsession", liaison::oublier_session);
}

fn systeme(route: &mut Router) {
    route.get("/health", sante::show);
    route.get("/system", systeme::show);
    route.get("/ota", systeme::ota);
    route.get("/checksums", systeme::sommes);
    route.post("/checksums", systeme::lire_sommes);
    route.post("/presence", systeme::presence);
    route.post("/read", systeme::lire);
    route.get("/journal", systeme::journal);
    route.delete("/journal", systeme::vider_journal);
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
    route.post("/command", commande::store).middleware(corps);
    route.get("/beanpresets", grains::fiches);
    route.post("/beanpresets", grains::memoriser).middleware(photo);
    route.delete("/beanpresets", grains::oublier);
    route.get("/beanpresets/image", grains::photo_fiche);
    route.post("/beans/visual", grains::illustrer).middleware(photo);
    route.get("/beans/visual/image", grains::photo_emplacement);
}
