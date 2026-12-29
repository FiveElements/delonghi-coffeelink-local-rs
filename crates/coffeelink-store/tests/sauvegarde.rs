#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use coffeelink_store::{Base, sauvegarder_avant_mise_a_jour as sauvegarder};
use serde_json::{Value, json};

/// Une base qui a servi, encore ouverte : ses dernières écritures ne sont que dans le journal WAL.
fn servie(dossier: &Path) -> (PathBuf, Base) {
    let chemin = dossier.join("lan-server.db");
    let base = Base::ouvrir(&chemin).unwrap();
    base.machine("m1").definir_meta("activeProfile", &json!({ "id": 3 }), 1).unwrap();
    (chemin, base)
}

fn noms(dossier: &Path) -> Vec<String> {
    let entrees = fs::read_dir(dossier.join("sauvegardes")).into_iter().flatten();
    let mut noms: Vec<_> = entrees.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    noms.sort();
    noms
}

fn repere(dossier: &Path) -> Option<String> {
    fs::read_to_string(dossier.join("lan-server.db.version")).ok()
}

#[test]
fn une_autre_version_copie_la_base_une_seule_fois() {
    let dossier = tempfile::tempdir().unwrap();
    let (chemin, base) = servie(dossier.path());

    // Rien ne dit encore quelle version a servi : 0.1.2 ou Node.js.
    let copie = sauvegarder(&chemin, "0.1.3").unwrap().unwrap();
    assert!(copie.to_str().unwrap().ends_with("-inconnue.db"), "{copie:?}");
    assert_eq!(repere(dossier.path()).as_deref(), Some("0.1.3"));
    assert_eq!(sauvegarder(&chemin, "0.1.3").unwrap(), None);

    base.machine("m1").definir_meta("activeProfile", &json!({ "id": 4 }), 2).unwrap();
    let suivante = sauvegarder(&chemin, "0.2.0").unwrap().unwrap();
    assert!(suivante.to_str().unwrap().ends_with("-v0.1.3.db"), "{suivante:?}");
    // Un retour en arrière est aussi un changement de version.
    assert!(sauvegarder(&chemin, "0.1.3").unwrap().is_some());

    for (copie, profil) in [(copie, 3), (suivante, 4)] {
        let lu: Option<Value> = Base::ouvrir(&copie).unwrap().machine("m1").meta("activeProfile").unwrap();
        assert_eq!(lu, Some(json!({ "id": profil })));
    }
}

#[test]
fn une_base_neuve_ou_vide_n_est_pas_copiee() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("sous/lan-server.db");
    let sous = chemin.parent().unwrap();
    assert_eq!(sauvegarder(&chemin, "0.1.2").unwrap(), None, "absente");
    assert_eq!(repere(sous).as_deref(), Some("0.1.2"), "la prochaine copie saura d'où elle vient");
    assert!(!chemin.exists());
    fs::write(&chemin, "").unwrap();
    assert_eq!(sauvegarder(&chemin, "0.1.3").unwrap(), None, "sans contenu");
    drop(Base::ouvrir(&chemin).unwrap());
    assert_eq!(sauvegarder(&chemin, "0.1.4").unwrap(), None, "jamais servie");
    assert!(!sous.join("sauvegardes").exists());

    assert_eq!(sauvegarder(Path::new(":memory:"), "0.1.3").unwrap(), None);
    assert!(!Path::new(":memory:.version").exists());
}

#[test]
fn seules_nos_cinq_dernieres_copies_restent() {
    let dossier = tempfile::tempdir().unwrap();
    let (chemin, _base) = servie(dossier.path());
    let sauvegardes = dossier.path().join("sauvegardes");
    fs::create_dir(&sauvegardes).unwrap();
    let anciennes = (1..=6).map(|n| format!("lan-server-2020010{n}-000000-v0.0.{n}.db")).collect::<Vec<_>>();
    let etrangers = [
        "autre-20200101-000000-v0.0.1.db",
        "lan-server-20200101-000000-v0.0.1.db.gz",
        "lan-server-20200101-v0.0.1.db",
        "lan-server-20200101-000000-avant travaux.db",
        "lan-server.db",
    ];
    for nom in anciennes.iter().map(String::as_str).chain(etrangers) {
        fs::write(sauvegardes.join(nom), "x").unwrap();
    }

    let copie = sauvegarder(&chemin, "0.1.3").unwrap().unwrap();
    let restent = noms(dossier.path());
    for nom in etrangers {
        assert!(restent.iter().any(|n| n == nom), "{nom} a disparu");
    }
    let notres: Vec<_> = restent.iter().filter(|n| !etrangers.contains(&n.as_str())).collect();
    let mut attendues: Vec<_> = anciennes[2..].iter().collect();
    let faite = copie.file_name().unwrap().to_str().unwrap().to_owned();
    attendues.push(&faite);
    assert_eq!(notres, attendues);
}

#[test]
fn une_copie_interrompue_ne_passe_pas_pour_bonne() {
    let dossier = tempfile::tempdir().unwrap();
    let (chemin, _base) = servie(dossier.path());
    let sauvegardes = dossier.path().join("sauvegardes");
    fs::create_dir(&sauvegardes).unwrap();
    fs::write(sauvegardes.join("lan-server.partiel"), "début d'une copie coupée").unwrap();
    let copie = sauvegarder(&chemin, "0.1.3").unwrap().unwrap();
    assert_eq!(noms(dossier.path()), [copie.file_name().unwrap().to_str().unwrap()]);
    assert_eq!(Base::ouvrir(&copie).unwrap().machines().unwrap().len(), 1);
}

#[test]
fn un_echec_se_dit_et_sera_retente() {
    let dossier = tempfile::tempdir().unwrap();
    let (chemin, base) = servie(dossier.path());
    drop(base);
    let sauvegardes = dossier.path().join("sauvegardes");
    fs::write(&sauvegardes, "un fichier là où il faudrait un dossier").unwrap();
    sauvegarder(&chemin, "0.1.3").unwrap_err();
    assert_eq!(repere(dossier.path()), None);
    Base::ouvrir(&chemin).unwrap();

    fs::remove_file(&sauvegardes).unwrap();
    assert!(sauvegarder(&chemin, "0.1.3").unwrap().is_some());
}

#[test]
fn une_version_retenue_illisible_n_entre_pas_dans_un_nom() {
    let dossier = tempfile::tempdir().unwrap();
    let (chemin, _base) = servie(dossier.path());
    fs::write(dossier.path().join("lan-server.db.version"), "../../ailleurs").unwrap();
    let copie = sauvegarder(&chemin, "0.1.3").unwrap().unwrap();
    assert!(copie.to_str().unwrap().ends_with("-inconnue.db"), "{copie:?}");
}

#[cfg(unix)]
#[test]
fn la_copie_a_les_droits_de_la_base() {
    use std::os::unix::fs::PermissionsExt as _;
    let dossier = tempfile::tempdir().unwrap();
    let (chemin, _base) = servie(dossier.path());
    fs::set_permissions(&chemin, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(dossier.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let copie = sauvegarder(&chemin, "0.1.3").unwrap().unwrap();
    let droits = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((droits(&copie), droits(copie.parent().unwrap())), (0o600, 0o700));
}
