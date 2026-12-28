use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::http::handlers::mcp;

/// Hors des groupes `web` et `api` : ni session ni préfixe, l'accès tient au seul jeton.
/// `garde_navigateur`, global, s'applique ici comme partout.
pub fn routes(route: &mut Router) {
    let corps = LimitBody::bytes(mcp::CORPS);
    route.post("/mcp", mcp::servir).middleware(corps);
    // Le protocole répond lui-même 405 à ces méthodes : sans session, il n'y a rien à suivre ni à fermer.
    route.get("/mcp", mcp::servir);
    route.delete("/mcp", mcp::servir);
}
