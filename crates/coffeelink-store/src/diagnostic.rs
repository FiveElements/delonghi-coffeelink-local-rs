//! L'état du stockage, sans avoir à ouvrir le fichier.

use diesel::prelude::*;
use diesel::sql_types::Text;

use crate::{Base, Comptes, Result, entier, lister_machines};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Vide pour une base en mémoire.
    pub fichier: String,
    pub schema: i32,
    pub journal: String,
    pub synchronous: i32,
    pub sqlite: String,
    pub octets: i64,
    /// Ce que contient chaque machine, par identifiant.
    pub machines: Vec<(String, Comptes)>,
}

#[derive(QueryableByName)]
struct Texte {
    #[diesel(sql_type = Text)]
    t: String,
}

pub(crate) fn texte(c: &mut SqliteConnection, requete: &str) -> Result<String> {
    Ok(diesel::sql_query(requete).get_result::<Texte>(c)?.t)
}

impl Base {
    pub fn diagnostic(&self) -> Result<Diagnostic> {
        let mut diagnostic = self.lire(|c| {
            let pages = entier(c, "SELECT page_count AS n FROM pragma_page_count")?;
            let taille = entier(c, "SELECT page_size AS n FROM pragma_page_size")?;
            Ok(Diagnostic {
                fichier: texte(c, "SELECT coalesce(file, '') AS t FROM pragma_database_list WHERE name = 'main'")?,
                schema: entier(c, "SELECT user_version AS n FROM pragma_user_version")?,
                journal: texte(c, "SELECT journal_mode AS t FROM pragma_journal_mode")?,
                synchronous: entier(c, "SELECT synchronous AS n FROM pragma_synchronous")?,
                sqlite: texte(c, "SELECT sqlite_version() AS t")?,
                octets: i64::from(pages) * i64::from(taille),
                machines: lister_machines(c)?.into_iter().map(|m| (m.id, Comptes::default())).collect(),
            })
        })?;
        for (id, comptes) in &mut diagnostic.machines {
            *comptes = self.machine(id.as_str()).comptes()?;
        }
        Ok(diagnostic)
    }
}
