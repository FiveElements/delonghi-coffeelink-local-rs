use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Une application de test, sans machine configurée.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([
        ("APP_ENV", "testing"),
        ("APP_DEBUG", "true"),
        ("CACHE_STORE", "memory"),
        ("SESSION_DRIVER", "memory"),
        ("COFFEELINK_SERVER_IP", ""),
        ("MACHINE_IP", ""),
        ("LANIP_KEY", ""),
        ("ALLOWED_HOSTS", ""),
        ("DATABASE_FILE", ":memory:"),
    ])
}
