//! Une copie de la base avant qu'une autre version de l'application ne s'en serve.
//!
//! La version du dernier démarrage est retenue dans un fichier à côté de la base, pas dedans : le
//! schéma et le contenu restent ceux que la version Node.js connaît, et une base restaurée ou reprise
//! n'emporte pas avec elle une version qui n'est pas la sienne.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use diesel::connection::SimpleConnection as _;
use diesel::prelude::*;
use diesel::sql_types::Text;

use crate::diagnostic::texte;
use crate::{Erreur, Result, VERSION_SCHEMA, entier};

const DOSSIER: &str = "sauvegardes";
const GARDEES: usize = 5;
/// Ce que porte le nom quand rien ne dit quelle version a servi en dernier.
const INCONNUE: &str = "inconnue";

/// Vrai dès que la base contient autre chose que la première machine, telle que créée.
const REMPLIE: &str = "SELECT (SELECT count(*) FROM machines) > 1
    OR EXISTS(SELECT 1 FROM machines WHERE data <> '{\"label\":null}')
    OR EXISTS(SELECT 1 FROM props) OR EXISTS(SELECT 1 FROM bean_systems) OR EXISTS(SELECT 1 FROM stats)
    OR EXISTS(SELECT 1 FROM recipes) OR EXISTS(SELECT 1 FROM meta) OR EXISTS(SELECT 1 FROM settings)
    OR EXISTS(SELECT 1 FROM bean_images) OR EXISTS(SELECT 1 FROM mcp_tokens) AS n";

/// Copie la base si `version` n'est pas celle du dernier démarrage, et rend le chemin de la copie.
///
/// À appeler avant [`crate::Base::ouvrir`]. Rien n'est copié d'une base absente, vide ou en mémoire.
///
/// # Errors
///
/// La version n'est alors pas retenue : le démarrage suivant réessaiera.
pub fn sauvegarder_avant_mise_a_jour(base: &Path, version: &str) -> Result<Option<PathBuf>> {
    let (Some(fichier), Some(nom)) = (base.file_name(), base.file_stem().and_then(OsStr::to_str)) else {
        return Err(Erreur::Chemin);
    };
    if fichier == ":memory:" {
        return Ok(None);
    }
    let repere = accoler(base, ".version");
    let precedente = match fs::read(&repere) {
        Ok(lu) => Some(String::from_utf8_lossy(&lu).trim().to_owned()),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    if precedente.as_deref() == Some(version) {
        return Ok(None);
    }
    let parent = base.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(parent)?;

    // Écrit avant la copie, mis en place après : un disque plein ne doit pas la faire refaire à chaque
    // démarrage, ce qui chasserait une à une les bonnes copies.
    let futur = accoler(base, ".version.partiel");
    let mut f = File::create(&futur)?;
    f.write_all(version.as_bytes())?;
    f.sync_all()?;
    drop(f);

    let copie = match fs::metadata(base) {
        Ok(m) if m.len() > 0 => {
            let mut c = SqliteConnection::establish(base.to_str().ok_or(Erreur::Chemin)?)?;
            c.batch_execute("PRAGMA busy_timeout = 5000")?;
            // Un autre schéma sera refusé sans être touché : ce n'est pas encore une mise à jour.
            if entier(&mut c, "SELECT user_version AS n FROM pragma_user_version")? != VERSION_SCHEMA {
                fs::remove_file(&futur)?;
                return Ok(None);
            }
            if entier(&mut c, REMPLIE)? == 0 {
                None
            } else {
                let precedente = precedente.filter(|v| est_version(v)).map_or(INCONNUE.into(), |v| format!("v{v}"));
                Some(copier(&mut c, base, &parent.join(DOSSIER), nom, &precedente)?)
            }
        }
        Ok(_) => None,
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    fs::rename(&futur, &repere)?;
    if let Some(copie) = &copie {
        faire_de_la_place(copie, nom);
    }
    Ok(copie)
}

/// `VACUUM INTO` prend aussi ce qui n'est encore que dans le journal WAL. La copie ne reçoit son nom
/// qu'une fois entière et sur le disque.
fn copier(c: &mut SqliteConnection, base: &Path, dossier: &Path, nom: &str, precedente: &str) -> Result<PathBuf> {
    if !dossier.exists() {
        fs::create_dir_all(dossier)?;
        if let Some(parent) = base.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::set_permissions(dossier, fs::metadata(parent)?.permissions())?;
        }
    }
    let partielle = dossier.join(format!("{nom}.partiel"));
    let suite = (|| {
        // Vidée de ce qu'une copie interrompue y a laissé. SQLite accepte un fichier vide : il a donc
        // les droits de la base avant de contenir la moindre clé.
        File::create(&partielle)?;
        fs::set_permissions(&partielle, fs::metadata(base)?.permissions())?;
        diesel::sql_query("VACUUM INTO ?").bind::<Text, _>(partielle.to_str().ok_or(Erreur::Chemin)?).execute(c)?;
        OpenOptions::new().write(true).open(&partielle)?.sync_all()?;
        let date = texte(c, "SELECT strftime('%Y%m%d-%H%M%S', 'now') AS t")?;
        let copie = dossier.join(format!("{nom}-{date}-{precedente}.db"));
        fs::rename(&partielle, &copie)?;
        Ok(copie)
    })();
    if suite.is_err() {
        let _ = fs::remove_file(&partielle);
    }
    // Le nom aussi doit être sur le disque ; Windows ne sait pas l'attendre pour un dossier.
    if let Ok(d) = File::open(dossier) {
        let _ = d.sync_all();
    }
    suite
}

/// Retire nos copies les plus anciennes, et rien d'autre. Un échec attendra la prochaine fois.
fn faire_de_la_place(copie: &Path, nom: &str) {
    let Some(entrees) = copie.parent().and_then(|dossier| fs::read_dir(dossier).ok()) else { return };
    let mut autres: Vec<_> = entrees
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        // Celle qui vient d'être faite reste, même si l'horloge a reculé.
        .filter(|p| p != copie && p.file_name().and_then(OsStr::to_str).is_some_and(|f| est_copie(f, nom)))
        .collect();
    // La date est en tête du nom : l'ordre des noms est celui des copies.
    autres.sort();
    let en_trop = autres.len().saturating_sub(GARDEES - 1);
    for ancienne in &autres[..en_trop] {
        let _ = fs::remove_file(ancienne);
    }
}

/// Un nom que [`copier`] a pu donner : `<nom>-AAAAMMJJ-HHMMSS-<version>.db`.
fn est_copie(fichier: &str, nom: &str) -> bool {
    let chiffres = |s: &str, n: usize| s.len() == n && s.bytes().all(|o| o.is_ascii_digit());
    let reste = fichier.strip_prefix(nom).and_then(|r| r.strip_prefix('-')).and_then(|r| r.strip_suffix(".db"));
    let mut parties = reste.unwrap_or_default().splitn(3, '-');
    let (Some(jour), Some(heure), Some(version)) = (parties.next(), parties.next(), parties.next()) else {
        return false;
    };
    chiffres(jour, 8)
        && chiffres(heure, 6)
        && (version == INCONNUE || version.strip_prefix('v').is_some_and(est_version))
}

/// Ce fichier se modifie à la main : son contenu n'entre dans un nom que s'il ressemble à une version.
fn est_version(v: &str) -> bool {
    (1..=40).contains(&v.len()) && v.bytes().all(|o| o.is_ascii_alphanumeric() || b".-+".contains(&o))
}

fn accoler(base: &Path, suffixe: &str) -> PathBuf {
    let mut nom = base.as_os_str().to_owned();
    nom.push(suffixe);
    nom.into()
}
