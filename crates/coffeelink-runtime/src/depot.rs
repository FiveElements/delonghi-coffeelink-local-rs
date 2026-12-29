//! Ce qui a été lu sur une machine et mérite d'être conservé.
//!
//! Le runtime ne connaît pas la base : il dépose dans un canal, sans jamais attendre le disque sous
//! le verrou d'une session.

use coffeelink_core::grains::{Profil, Synchro};
use coffeelink_core::recettes::Lue;
use coffeelink_core::sommes::Sommes;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Donnee {
    pub machine: String,
    /// En millisecondes Unix.
    pub at: u64,
    pub contenu: Contenu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contenu {
    /// Couples (identifiant, valeur) d'une même réponse : ils se rangent ensemble ou pas du tout.
    Statistiques(Vec<(u16, u32)>),
    Sommes(Sommes),
    Dsn(String),
    /// Un profil de grains, et la propriété qui l'a porté.
    Grain {
        propriete: String,
        profil: Profil,
    },
    SynchroGrains(Synchro),
    /// Le profil que la machine vient de recevoir : elle ne dit jamais lequel est actif.
    ProfilImpose(u8),
    /// Couples (adresse, valeur), et la propriété qui les a portés s'il y en a une.
    Reglages {
        propriete: Option<String>,
        releve: Vec<(u32, u32)>,
        hex: String,
    },
    /// Une recette, des noms ou le modèle, sous la forme que la version Node.js range en base.
    Propriete {
        nom: String,
        lue: Lue,
    },
}
