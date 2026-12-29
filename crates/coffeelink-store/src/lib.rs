//! La base SQLite du serveur, partagée avec la version Node.js.
//!
//! Le schéma reste **v4** : ni migration, ni table ajoutée, tant qu'un retour à Node.js doit rester
//! possible. Les champs JSON que ce portage ne connaît pas encore sont rendus et réécrits intacts.
//!
//! Tout est synchrone, et une écriture attend le disque : depuis du code asynchrone, passer par un
//! fil bloquant, et jamais sous un verrou de session.
//!
//! ⚠️ La base contient les clés LAN et les numéros de série : la traiter comme un fichier de mots de
//! passe, et ne jamais journaliser une valeur de `meta`.

mod diagnostic;
mod jetons;
mod lecture;
mod machine;
mod sauvegarde;
mod schema;

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use diesel::connection::SimpleConnection as _;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer};
use diesel::upsert::excluded;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

pub use diagnostic::Diagnostic;
pub use jetons::Jeton;
use lecture::analyser;
pub use machine::{CleLan, Comptes, DonneesMachine, Image, Meta, Profil, Propriete, Recette, Statistique};
pub use sauvegarde::sauvegarder_avant_mise_a_jour;
use schema::{machines, settings};

/// Le schéma que ce code sait lire et écrire.
pub const VERSION_SCHEMA: i32 = 4;
/// La machine que décrivent les variables d'environnement.
pub const MACHINE_INITIALE: &str = "m1";
/// Le plus haut numéro de machine déjà attribué : un identifiant supprimé ne resservira pas.
const SEQUENCE: &str = "machineSeq";

/// Un objet JSON dont l'ordre des champs est conservé.
pub type Objet = Map<String, Value>;
pub type Result<T> = std::result::Result<T, Erreur>;

#[derive(Debug, thiserror::Error)]
pub enum Erreur {
    #[error("base inaccessible : {0}")]
    Connexion(#[from] ConnectionError),
    #[error("base de données : {0}")]
    Sql(#[from] diesel::result::Error),
    #[error("dossier de la base : {0}")]
    Dossier(#[from] std::io::Error),
    #[error("ligne illisible : {0}")]
    Json(#[from] serde_json::Error),
    /// Une valeur qu'on allait modifier puis ranger. Seule sa clé est citée.
    #[error("« {0} » est illisible dans la base : rien n'a été changé, pour ne pas l'effacer")]
    Illisible(String),
    #[error("chemin de base invalide : il doit être en UTF-8")]
    Chemin,
    #[error("base en schéma v{0}, plus récente que ce serveur (v{VERSION_SCHEMA})")]
    TropRecente(i32),
    #[error("base en schéma v{0} : la démarrer une fois avec la version Node.js, qui la mettra en v{VERSION_SCHEMA}")]
    TropAncienne(i32),
    #[error("ce fichier SQLite n'est pas une base de ce serveur")]
    Etrangere,
    #[error("SQLite a refusé un réglage de sécurité ({0})")]
    Reglage(&'static str),
    #[error("machine inconnue : {0}")]
    MachineInconnue(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct MachineEnregistree {
    pub id: String,
    pub cree: i64,
    /// Tout ce que porte la ligne, dont `label`.
    pub data: Objet,
}

impl MachineEnregistree {
    pub fn label(&self) -> Option<&str> {
        self.data.get("label").and_then(Value::as_str)
    }
}

pub struct Base(Mutex<SqliteConnection>);

impl Base {
    /// Ouvre la base, ou la crée au schéma v4 avec une première machine.
    pub fn ouvrir(chemin: &Path) -> Result<Self> {
        if let Some(dossier) = chemin.parent() {
            std::fs::create_dir_all(dossier)?;
        }
        Self::preparer(chemin.to_str().ok_or(Erreur::Chemin)?)
    }

    /// Une base jetable, pour les tests.
    pub fn en_memoire() -> Result<Self> {
        Self::preparer(":memory:")
    }

    fn preparer(adresse: &str) -> Result<Self> {
        let mut c = SqliteConnection::establish(adresse)?;
        // L'attente d'abord : les réglages suivants peuvent rencontrer un verrou.
        for reglage in ["busy_timeout = 5000", "journal_mode = WAL", "synchronous = FULL", "foreign_keys = ON"] {
            c.batch_execute(&format!("PRAGMA {reglage}"))?;
        }
        // SQLite ignore en silence un réglage qu'il ne peut pas appliquer.
        if entier(&mut c, "SELECT synchronous AS n FROM pragma_synchronous")? != 2 {
            return Err(Erreur::Reglage("synchronous = FULL"));
        }
        if entier(&mut c, "SELECT foreign_keys AS n FROM pragma_foreign_keys")? != 1 {
            return Err(Erreur::Reglage("foreign_keys = ON"));
        }
        // La version est lue sous le verrou d'écriture : deux démarrages simultanés ne créent qu'un schéma.
        c.immediate_transaction(|c| match entier(c, "SELECT user_version AS n FROM pragma_user_version")? {
            0 if entier(c, "SELECT count(*) AS n FROM sqlite_master")? > 0 => Err(Erreur::Etrangere),
            0 => creer_schema(c),
            VERSION_SCHEMA => Ok(()),
            v if v > VERSION_SCHEMA => Err(Erreur::TropRecente(v)),
            v => Err(Erreur::TropAncienne(v)),
        })?;
        Ok(Self(Mutex::new(c)))
    }

    /// Exécute `f` sur la connexion, sans transaction explicite : pour une seule instruction.
    fn lire<T>(&self, f: impl FnOnce(&mut SqliteConnection) -> Result<T>) -> Result<T> {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Tout ou rien.
    fn ecrire<T>(&self, f: impl FnOnce(&mut SqliteConnection) -> Result<T>) -> Result<T> {
        self.lire(|c| c.immediate_transaction(f))
    }

    /// Les données d'une machine. Écrire pour une machine absente échoue.
    pub fn machine(&self, id: impl Into<String>) -> DonneesMachine<'_> {
        DonneesMachine::new(self, id.into())
    }

    /// Dans l'ordre de leur création : la première est celle par défaut.
    pub fn machines(&self) -> Result<Vec<MachineEnregistree>> {
        self.lire(lister_machines)
    }

    /// Crée une machine sous un identifiant jamais attribué.
    pub fn creer_machine(&self, label: Option<&str>, at: i64) -> Result<MachineEnregistree> {
        self.ecrire(|c| {
            let dernier = plus_haut_numero(c)?;
            let id = format!("m{}", dernier + 1);
            let mut data = Objet::new();
            data.insert("label".into(), label.into());
            diesel::insert_into(machines::table)
                .values((machines::id.eq(&id), machines::cree.eq(at), machines::data.eq(serde_json::to_string(&data)?)))
                .execute(c)?;
            definir_reglage(c, SEQUENCE, &(dernier + 1).into(), at)?;
            Ok(MachineEnregistree { id, cree: at, data })
        })
    }

    pub fn renommer_machine(&self, id: &str, label: Option<&str>) -> Result<()> {
        self.ecrire(|c| {
            let texte: Option<String> = machines::table.find(id).select(machines::data).first(c).optional()?;
            let mut data: Objet = analyser(&texte.ok_or_else(|| Erreur::MachineInconnue(id.into()))?)?;
            data.insert("label".into(), label.into());
            diesel::update(machines::table.find(id))
                .set(machines::data.eq(serde_json::to_string(&data)?))
                .execute(c)?;
            Ok(())
        })
    }

    /// Supprime une machine et toutes ses données. Rend `false` si elle n'existait pas.
    pub fn supprimer_machine(&self, id: &str, at: i64) -> Result<bool> {
        self.ecrire(|c| {
            let dernier = plus_haut_numero(c)?;
            let supprimee = diesel::delete(machines::table.find(id)).execute(c)? > 0;
            if supprimee {
                definir_reglage(c, SEQUENCE, &dernier.into(), at)?;
            }
            Ok(supprimee)
        })
    }

    /// Un réglage global. Une valeur illisible compte comme absente.
    pub fn reglage<T: DeserializeOwned>(&self, cle: &str) -> Result<Option<T>> {
        self.lire(|c| lire_reglage(c, cle))
    }

    pub fn definir_reglage(&self, cle: &str, valeur: &Value, at: i64) -> Result<()> {
        self.lire(|c| definir_reglage(c, cle, valeur, at))
    }

    pub fn effacer_reglage(&self, cle: &str) -> Result<()> {
        self.lire(|c| {
            diesel::delete(settings::table.find(cle)).execute(c)?;
            Ok(())
        })
    }
}

#[derive(QueryableByName)]
struct Entier {
    #[diesel(sql_type = Integer)]
    n: i32,
}

fn entier(c: &mut SqliteConnection, requete: &str) -> Result<i32> {
    Ok(diesel::sql_query(requete).get_result::<Entier>(c)?.n)
}

fn creer_schema(c: &mut SqliteConnection) -> Result<()> {
    // Sans `\r` : le texte du schéma est conservé par SQLite, il doit être le même partout.
    c.batch_execute(&include_str!("schema-v4.sql").replace('\r', ""))?;
    diesel::sql_query(
        "INSERT INTO machines(id, createdAt, data) VALUES(?, CAST(unixepoch('subsec') * 1000 AS INTEGER), '{\"label\":null}')",
    )
    .bind::<diesel::sql_types::Text, _>(MACHINE_INITIALE)
    .execute(c)?;
    c.batch_execute(&format!("PRAGMA user_version = {VERSION_SCHEMA}"))?;
    Ok(())
}

fn lister_machines(c: &mut SqliteConnection) -> Result<Vec<MachineEnregistree>> {
    let lignes: Vec<(String, i64, String)> = machines::table.order((machines::cree, machines::id)).load(c)?;
    lignes.into_iter().map(|(id, cree, data)| Ok(MachineEnregistree { id, cree, data: analyser(&data)? })).collect()
}

fn plus_haut_numero(c: &mut SqliteConnection) -> Result<i64> {
    let ids: Vec<String> = machines::table.select(machines::id).load(c)?;
    let utilises = ids.iter().filter_map(|id| id.strip_prefix('m')?.parse::<i64>().ok());
    // Illisible, elle ne compte pas pour zéro : un identifiant resservirait.
    let memorise = a_reecrire::<i64>(SEQUENCE, texte_reglage(c, SEQUENCE)?)?.unwrap_or(0);
    Ok(utilises.fold(memorise, i64::max))
}

fn lire_reglage<T: DeserializeOwned>(c: &mut SqliteConnection, cle: &str) -> Result<Option<T>> {
    Ok(texte_reglage(c, cle)?.and_then(|t| analyser(&t).ok()))
}

fn texte_reglage(c: &mut SqliteConnection, cle: &str) -> Result<Option<String>> {
    Ok(settings::table.find(cle).select(settings::value).first(c).optional()?)
}

/// Une valeur relue pour être réécrite : illisible, elle n'est pas absente.
fn a_reecrire<T: DeserializeOwned>(cle: &str, texte: Option<String>) -> Result<Option<T>> {
    texte.map(|t| analyser(&t).map_err(|_| Erreur::Illisible(cle.into()))).transpose()
}

fn definir_reglage(c: &mut SqliteConnection, cle: &str, valeur: &Value, at: i64) -> Result<()> {
    diesel::insert_into(settings::table)
        .values((settings::key.eq(cle), settings::value.eq(valeur.to_string()), settings::at.eq(at)))
        .on_conflict(settings::key)
        .do_update()
        .set((settings::value.eq(excluded(settings::value)), settings::at.eq(excluded(settings::at))))
        .execute(c)?;
    Ok(())
}

#[derive(QueryableByName)]
struct Identifiant {
    #[diesel(sql_type = BigInt)]
    id: i64,
}
