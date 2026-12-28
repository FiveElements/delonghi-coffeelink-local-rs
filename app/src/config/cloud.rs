use laravel::config::Section;

/// Accès au compte De'Longhi, pour la seule découverte de la clé LAN.
///
/// Chaque valeur manquante vient de `cloud-app.json` : ce sont les constantes de l'application
/// officielle, identiques pour tout le monde, qui n'ouvrent rien sans un compte.
// Pas de `Debug` : cette section peut porter un jeton de compte.
#[derive(Clone, Section)]
pub struct ReglagesCloud {
    #[env("GIGYA_API_KEY")]
    pub gigya_cle: Option<String>,
    #[env("GIGYA_DATACENTER")]
    pub gigya_centre: Option<String>,
    #[env("AYLA_APP_ID")]
    pub ayla_id: Option<String>,
    #[env("AYLA_APP_SECRET")]
    pub ayla_secret: Option<String>,
    #[env("AYLA_REFRESH_PATH")]
    pub ayla_renouvellement: Option<String>,
    /// Un jeton d'accès déjà en main, utilisé quand aucun identifiant n'est donné.
    #[env("AYLA_TOKEN")]
    pub ayla_jeton: Option<String>,

    // Adresses des services, à ne changer que pour un faux serveur d'essai.
    #[env("GIGYA_URL")]
    pub gigya_url: Option<String>,
    #[env("AYLA_USER_URL")]
    pub ayla_comptes_url: Option<String>,
    #[env("AYLA_DEVICE_URL")]
    pub ayla_appareils_url: Option<String>,
}
