use laravel::config;
use laravel::config::cors::Cors;

/// Aucun chemin ne répond à une autre origine. Le défaut du framework ouvre `api/*` à tous les
/// sites, ce qui laisserait n'importe quelle page web piloter la machine.
#[config::section]
fn cors() -> Cors {
    Cors { paths: Vec::new(), ..Cors::default() }
}
