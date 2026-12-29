#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use coffeelink_store::{Base, CleLan, Comptes, DonneesMachine, Erreur, Image, Objet, Profil, Propriete, Recette};
use diesel::connection::SimpleConnection as _;
use diesel::prelude::*;
use diesel::sql_types::{Integer, Text};
use serde_json::{Value, json};

fn objet(v: Value) -> Objet {
    let Value::Object(o) = v else { panic!("objet attendu") };
    o
}

fn directe(chemin: &Path) -> SqliteConnection {
    SqliteConnection::establish(chemin.to_str().unwrap()).unwrap()
}

/// Un fichier SQLite préparé à la main.
fn fichier(dossier: &tempfile::TempDir, sql: &str) -> PathBuf {
    let chemin = dossier.path().join("lan-server.db");
    directe(&chemin).batch_execute(sql).unwrap();
    chemin
}

#[derive(QueryableByName)]
struct Definition {
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    sql: String,
}

#[derive(QueryableByName)]
struct Version {
    #[diesel(sql_type = Integer)]
    user_version: i32,
}

#[test]
fn une_base_neuve_a_exactement_le_schema_de_node() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("sous/dossier/lan-server.db");
    let base = Base::ouvrir(&chemin).unwrap();
    let machines = base.machines().unwrap();
    assert_eq!((machines.len(), machines[0].id.as_str(), machines[0].label()), (1, "m1", None));
    assert!(machines[0].cree > 1_700_000_000_000);
    drop(base);

    let mut c = directe(&chemin);
    let attendu: Value = serde_json::from_str(include_str!("../../../fixtures/schema-v4.json")).unwrap();
    let requete = "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name";
    let objets: Vec<Definition> = diesel::sql_query(requete).load(&mut c).unwrap();
    let objets: Vec<Value> = objets.into_iter().map(|d| json!({ "name": d.name, "sql": d.sql })).collect();
    let version: Version = diesel::sql_query("PRAGMA user_version").get_result(&mut c).unwrap();
    assert_eq!(json!({ "version": version.user_version, "objets": objets }), attendu);
}

#[test]
fn une_base_qu_on_ne_sait_pas_lire_est_refusee_sans_y_toucher() {
    type Attendu = fn(&Erreur) -> bool;
    let cas: [(&str, Attendu); 3] = [
        ("CREATE TABLE t(a); PRAGMA user_version = 5", |e| matches!(e, Erreur::TropRecente(5))),
        ("CREATE TABLE t(a); PRAGMA user_version = 3", |e| matches!(e, Erreur::TropAncienne(3))),
        ("CREATE TABLE t(a)", |e| matches!(e, Erreur::Etrangere)),
    ];
    for (sql, attendu) in cas {
        let dossier = tempfile::tempdir().unwrap();
        let chemin = fichier(&dossier, sql);
        assert!(attendu(&Base::ouvrir(&chemin).err().unwrap()), "{sql}");
        let requete = "SELECT name, sql FROM sqlite_master";
        let objets: Vec<Definition> = diesel::sql_query(requete).load(&mut directe(&chemin)).unwrap();
        assert_eq!(objets.len(), 1);
    }
}

#[test]
fn un_identifiant_supprime_ne_ressert_jamais() {
    let base = Base::en_memoire().unwrap();
    assert_eq!(base.creer_machine(Some("Bureau"), 1).unwrap().id, "m2");
    assert!(base.supprimer_machine("m2", 2).unwrap());
    assert!(!base.supprimer_machine("m2", 3).unwrap());
    assert_eq!(base.creer_machine(None, 4).unwrap().id, "m3");
    assert_eq!(base.reglage::<i64>("machineSeq").unwrap(), Some(3));
}

#[test]
fn les_champs_inconnus_survivent_dans_leur_ordre() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("lan-server.db");
    drop(Base::ouvrir(&chemin).unwrap());
    let texte = r#"{"zeta":1e-7,"label":"A","alpha":[1.5,null,"é"]}"#;
    directe(&chemin).batch_execute(&format!("UPDATE machines SET data = '{texte}'")).unwrap();

    let base = Base::ouvrir(&chemin).unwrap();
    base.renommer_machine("m1", Some("B")).unwrap();
    let data = &base.machines().unwrap()[0].data;
    assert_eq!(serde_json::to_string(data).unwrap(), texte.replace("\"A\"", "\"B\""));
    assert!(matches!(base.renommer_machine("m9", None), Err(Erreur::MachineInconnue(_))));
}

#[test]
fn chaque_machine_garde_ses_donnees() {
    let base = Base::en_memoire().unwrap();
    base.creer_machine(None, 1).unwrap();
    for (id, n) in [("m1", 1), ("m2", 2)] {
        let m = base.machine(id);
        for at in [10, 20] {
            let p = Propriete {
                nom: "p".into(),
                at,
                genre: (at == 10).then(|| "x".into()),
                data: objet(json!({ "n": n })),
            };
            m.enregistrer_propriete(&p).unwrap();
            assert_eq!(m.propriete("p").unwrap(), Some(p), "un genre absent remplace le précédent");
        }
        m.enregistrer_profil(&Profil { index: 1, at: 30, data: objet(json!({ "n": n })) }).unwrap();
        m.enregistrer_statistiques(&[(1, n), (2, n)], 40).unwrap();
        m.enregistrer_recette(&Recette { id: "r".into(), at: 50, data: objet(json!({ "id": "r" })) }).unwrap();
        m.enregistrer_image("b1", &Image { mime: "image/png".into(), octets: vec![0, 255], at: 60 }).unwrap();
        assert_eq!(m.meta::<i64>("importedAt").unwrap(), Some(40), "les saisies ne datent pas l'import");
    }
    let un = Comptes { proprietes: 1, statistiques: 2, profils: 1, recettes: 1, images: 1 };
    assert_eq!(base.machine("m1").reinitialiser().unwrap(), un);
    assert_eq!(base.machine("m1").comptes().unwrap(), Comptes::default());
    assert_eq!(base.machine("m2").comptes().unwrap(), un);
    assert_eq!(base.machine("m2").statistiques().unwrap()[0].valeur, 2);
    assert_eq!(base.machine("m2").recettes().unwrap()[0].data["updatedAt"], 50);

    base.supprimer_machine("m2", 70).unwrap();
    assert_eq!(base.machine("m2").comptes().unwrap(), Comptes::default());
    assert!(base.machine("m2").definir_meta("x", &json!(1), 80).is_err(), "machine supprimée");
}

#[test]
fn les_sommes_de_controle_gardent_la_paire() {
    let base = Base::en_memoire().unwrap();
    let m = base.machine("m1");
    assert_eq!(m.enregistrer_sommes(&objet(json!({ "a": 1 })), 1).unwrap(), None);
    let precedent = objet(json!({ "at": 1, "a": 1 }));
    assert_eq!(m.enregistrer_sommes(&objet(json!({ "a": 2 })), 2).unwrap(), Some(precedent.clone()));
    assert_eq!(m.meta::<Objet>("checksumsPrev").unwrap(), Some(precedent));
}

#[test]
fn la_liaison_se_lit_comme_node_l_ecrit() {
    let base = Base::en_memoire().unwrap();
    let m = base.machine("m1");
    assert!(m.cle_lan().unwrap().is_none() && m.adresse().unwrap().is_none());
    m.definir_meta("machineIp", &json!({ "value": "192.0.2.10", "at": 1 }), 1).unwrap();
    m.definir_dsn("AC000W0TEST", 1).unwrap();
    assert_eq!(m.adresse().unwrap().as_deref(), Some("192.0.2.10"));
    assert_eq!(m.dsn().unwrap().as_deref(), Some("AC000W0TEST"));
    for id in [json!(42), json!("42")] {
        m.definir_meta("lanKey", &json!({ "lanip_key": "abc=", "lanip_key_id": id, "at": 1 }), 1).unwrap();
        assert!(m.cle_lan().unwrap() == Some(CleLan { cle: "abc=".into(), id: 42 }));
    }
    assert!(m.effacer_meta("lanKey").unwrap());
    assert!(!m.effacer_meta("lanKey").unwrap());
}

#[test]
fn un_jeton_se_revoque_une_seule_fois() {
    let base = Base::en_memoire().unwrap();
    let id = base.creer_jeton("poste", "empreinte", "lecture", 1).unwrap();
    assert!(base.creer_jeton("autre", "empreinte", "lecture", 1).is_err(), "empreinte unique");
    base.noter_usage_jeton(id, 2).unwrap();
    assert!(base.revoquer_jeton(id, 3).unwrap());
    assert!(!base.revoquer_jeton(id, 4).unwrap());
    let jeton = base.jeton_par_empreinte("empreinte").unwrap().unwrap();
    assert_eq!((jeton.id, jeton.utilise, jeton.revoque), (id, Some(2), Some(3)));
    assert_eq!(base.jetons().unwrap(), [jeton]);
}

/// Ce que laisse un `slice` de JavaScript au milieu d'un emoji.
const COUPE: &str = r#"\ud83e"#;

#[test]
fn un_texte_coupe_par_node_n_efface_rien() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("lan-server.db");
    drop(Base::ouvrir(&chemin).unwrap());
    let sql = format!(
        r#"UPDATE machines SET data = '{{"label":"Cuisine {COUPE}","autre":1}}';
           INSERT INTO meta VALUES('m1', 'beanPresets', '[{{"id":"b1","name":"Grain {COUPE}"}}]', 1);
           INSERT INTO recipes VALUES('m1', 'r', 1, '{{"id":"r","name":"{COUPE}"}}');"#
    );
    directe(&chemin).batch_execute(&sql).unwrap();

    let base = Base::ouvrir(&chemin).unwrap();
    assert_eq!(base.machines().unwrap()[0].label(), Some("Cuisine "));
    base.renommer_machine("m1", Some("B")).unwrap();
    assert_eq!(base.machines().unwrap()[0].data["autre"], 1);
    let m = base.machine("m1");
    assert_eq!(m.meta::<Value>("beanPresets").unwrap(), Some(json!([{ "id": "b1", "name": "Grain " }])));
    assert_eq!((m.metas().unwrap().len(), m.recettes().unwrap().len()), (1, 1));
}

#[test]
fn une_valeur_illisible_n_est_jamais_ecrasee() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("lan-server.db");
    drop(Base::ouvrir(&chemin).unwrap());
    let sql = "INSERT INTO meta VALUES('m1', 'reglages', '{', 1), ('m1', 'checksums', '[]', 1);
               INSERT INTO settings VALUES('machineSeq', 'x', 1)";
    directe(&chemin).batch_execute(sql).unwrap();

    let base = Base::ouvrir(&chemin).unwrap();
    let m = base.machine("m1");
    let illisible = |e: Erreur, attendue: &str| matches!(e, Erreur::Illisible(cle) if cle == attendue);
    assert!(illisible(m.noter_reglages(&[(63, 1)], "x", 2).unwrap_err(), "reglages"));
    assert!(illisible(m.enregistrer_sommes(&objet(json!({ "a": 1 })), 2).unwrap_err(), "checksums"));
    assert!(illisible(base.creer_machine(None, 2).unwrap_err(), "machineSeq"));
    assert!(illisible(m.meta_a_reecrire::<Value>("reglages").unwrap_err(), "reglages"));
    assert_eq!(m.meta_a_reecrire::<Value>("absente").unwrap(), None);
    // Une simple lecture s'en passe.
    assert_eq!(m.meta::<Value>("reglages").unwrap(), None);
    assert_eq!((base.machines().unwrap().len(), m.meta::<Value>("checksums").unwrap()), (1, Some(json!([]))));
}

#[test]
fn un_ensemble_entre_en_entier_ou_pas_du_tout() {
    let base = Base::en_memoire().unwrap();
    let m = base.machine("m1");
    let ecrire = |m: &DonneesMachine<'_>| {
        m.definir_meta("a", &json!(1), 1)?;
        m.enregistrer_statistiques(&[(1, 1)], 1)?;
        m.meta::<i64>("a")
    };
    let rate: Result<(), _> = m.ensemble(|m| ecrire(m).and(Err(Erreur::Chemin)));
    assert!(rate.is_err());
    assert_eq!((m.metas().unwrap().len(), m.comptes().unwrap()), (0, Comptes::default()));
    assert_eq!(m.ensemble(ecrire).unwrap(), Some(1));
    assert_eq!(m.comptes().unwrap().statistiques, 1);
}
