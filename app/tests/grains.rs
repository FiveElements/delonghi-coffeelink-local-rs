#![allow(clippy::unwrap_used)]

use coffeelink_store::{Base, Objet, Profil, Propriete};
use diesel::connection::SimpleConnection as _;
use diesel::{Connection as _, SqliteConnection};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Le plus petit PNG que l'on accepte : sa signature.
const PNG: &str = "data:image/png;base64,iVBORw0KGgo=";

fn objet(valeur: Value) -> Objet {
    serde_json::from_value(valeur).unwrap()
}

fn profil(index: i64, at: i64, actif: bool) -> Profil {
    let data = json!({
        "index": index, "name": format!("Grain {index}"), "grinder": 4, "temperature": 3, "aroma": 2,
        "visible": true, "active": actif, "hex": "",
    });
    Profil { index, at, data: objet(data) }
}

#[laravel::test]
async fn les_profils_lus_se_montrent_avec_leur_visuel(app: Application) {
    let base = app.resolve::<Base>().await;
    let vide = app.get("/api/beanadapt").await.json();
    assert_eq!((&vide["beans"], &vide["activeBean"], &vide["scan"]), (&json!([]), &Value::Null, &Value::Null));
    assert_eq!(vide["sync"]["permis"], Value::Null, "ne pas savoir n'est pas refuser");

    let m = base.machine("m1");
    // Le 2 se croit encore actif : il a été lu avant que le 3 le devienne.
    for p in [profil(0, 1, false), profil(2, 1, true), profil(3, 2, true)] {
        m.enregistrer_profil(&p).unwrap();
    }
    assert_eq!(app.get("/api/beanadapt").await.json()["activeBean"], json!({ "index": 3, "disagree": false }));
    let data = objet(json!({ "selected": 2, "ecoulementMs": 9071, "espressos": 4, "mots": [], "hex": "" }));
    let nom = "d260_beansystem_sync_par".to_owned();
    m.enregistrer_propriete(&Propriete { nom, at: 3, genre: Some("beanSync".into()), data }).unwrap();

    let visuel = json!({ "index": 3, "roast": 4, "image": PNG });
    let change = app.post("/api/beans/visual").json(visuel).await.assert_ok().json();
    let vue = app.get("/api/beanadapt").await.json();
    assert_eq!(vue["activeBean"], json!({ "index": 2, "disagree": true }));
    let sync = json!({ "at": 3, "ecoulementMs": 9071, "ecoulementS": 9, "espressos": 4, "seuil": 5, "permis": false });
    assert_eq!(vue["sync"], sync);
    assert_eq!((&vue["beans"][0]["isToggle"], &vue["beans"][1]["imageAt"]), (&json!(true), &Value::Null));
    assert_eq!((&vue["beans"][2]["roast"], &vue["beans"][2]["imageAt"]), (&json!(4), &change["imageAt"]));
    assert_eq!(vue["bounds"]["temperature"], json!({ "min": 0, "max": 5, "verified": false }));
    assert_eq!(app.get("/api/beansystem").await.json()["beanSystems"]["3"]["name"], "Grain 3");

    app.get("/grains").await.assert_ok();
    for chemin in ["beanadapt", "beansystem", "beanpresets", "beans/visual/image", "beanpresets/image"] {
        app.get(format!("/api/{chemin}?machine=m9")).await.assert_status(404);
    }
}

#[laravel::test]
async fn une_photo_se_revalide_et_se_retire(app: Application) {
    let poser = async |image: Value| {
        app.post("/api/beans/visual").json(json!({ "index": 1, "roast": null, "image": image })).await
    };
    app.get("/api/beans/visual/image?index=1").await.assert_status(404);
    poser(json!(PNG)).await.assert_ok();
    let photo = app.get("/api/beans/visual/image?index=1").await;
    photo.assert_ok();
    photo.assert_header("content-type", "image/png");
    photo.assert_header("x-content-type-options", "nosniff");
    let etiquette = photo.header("etag").unwrap().to_owned();
    app.get("/api/beans/visual/image?index=1").header("if-none-match", &etiquette).await.assert_status(304);

    for refusee in [json!("data:image/svg+xml;base64,PHN2Zz4="), json!("data:image/jpeg;base64,iVBORw0KGgo="), json!(3)]
    {
        poser(refusee).await.assert_status(400);
    }
    app.get("/api/beans/visual/image?index=1").await.assert_ok();
    // Sans le champ `image`, la photo reste.
    app.post("/api/beans/visual").json(json!({ "index": 1, "roast": 2 })).await.assert_ok();
    app.get("/api/beans/visual/image?index=1").await.assert_ok();
    poser(Value::Null).await.assert_ok();
    app.get("/api/beans/visual/image?index=1").await.assert_status(404);
}

#[laravel::test]
async fn seules_les_routes_de_photo_acceptent_un_grand_corps(app: Application) {
    let gros = |octets: usize| json!({ "index": 1, "image": "x".repeat(octets) });
    // Lu, puis refusé pour ce qu'il contient.
    app.post("/api/beans/visual").json(gros(700_000)).await.assert_status(400);
    app.post("/api/beans/visual").json(gros(740_000)).await.assert_status(413);
    app.post("/api/beanadapt/save").json(gros(70_000)).await.assert_status(413);
    app.post("/api/beans/visual").header("content-type", "image/png").body("x").await.assert_status(415);
}

#[laravel::test]
async fn les_configurations_se_memorisent_se_modifient_et_s_oublient(app: Application) {
    let envoyer = async |corps: Value| app.post("/api/beanpresets").json(corps).await;
    let fiche = |id: Value, nom: &str| json!({ "id": id, "name": nom, "grinder": 4, "temperature": 0, "aroma": 5, "roast": 1, "image": PNG });
    let creee = envoyer(fiche(Value::Null, " vingt et un caractères")).await.assert_ok().json();
    assert_eq!((&creee["preset"]["id"], &creee["preset"]["name"]), (&json!("b1"), &json!(" vingt et un caractè")));
    assert!(creee["preset"]["imageAt"].is_i64());

    let mut changee = fiche(json!("b1"), "Autre");
    changee.as_object_mut().unwrap().remove("image");
    changee["roast"] = Value::Null;
    let changee = envoyer(changee).await.json();
    assert_eq!(changee["presets"].as_array().unwrap().len(), 1);
    assert_eq!((&changee["preset"]["name"], &changee["preset"]["roast"]), (&json!("Autre"), &Value::Null));
    assert_eq!(changee["preset"]["imageAt"], creee["preset"]["imageAt"], "la photo n'a pas bougé");
    assert_eq!(changee["preset"]["createdAt"], creee["preset"]["createdAt"]);
    app.get("/api/beanpresets/image?id=b1").await.assert_ok();

    for (champ, valeur) in [
        ("grinder", json!(0)),
        ("grinder", json!(8)),
        ("grinder", json!(3.5)),
        ("grinder", json!("4")),
        ("temperature", json!(6)),
        ("temperature", json!(-1)),
        ("aroma", json!(6)),
        ("aroma", Value::Null),
        ("roast", json!(5)),
        ("roast", json!("3")),
        ("image", json!("photo.png")),
    ] {
        let mut fausse = fiche(json!("b1"), "Refusée");
        fausse[champ] = valeur;
        envoyer(fausse).await.assert_status(400);
    }
    assert_eq!(app.get("/api/beanpresets").await.json()["presets"][0]["name"], "Autre");

    assert_eq!(app.delete("/api/beanpresets?id=b1").await.json(), json!({ "removed": true, "presets": [] }));
    assert_eq!(app.delete("/api/beanpresets?id=b1").await.json()["removed"], false);
    app.get("/api/beanpresets/image?id=b1").await.assert_status(404);
}

/// Une base sur disque, pour y écrire ce que le serveur n'écrirait jamais.
fn sur_disque() -> (tempfile::TempDir, Application, SqliteConnection) {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("lan-server.db").to_str().unwrap().to_owned();
    drop(Base::ouvrir(chemin.as_ref()).unwrap());
    let directe = SqliteConnection::establish(&chemin).unwrap();
    (dossier, app::testing::configure().with_env("DATABASE_FILE", chemin).create(), directe)
}

#[laravel::test]
async fn une_liste_coupee_par_node_se_garde_et_une_illisible_ne_s_ecrase_pas() {
    let (_dossier, app, mut directe) = sur_disque();
    let mut ranger = |cle: &str, valeur: &str| {
        let sql = format!("INSERT OR REPLACE INTO meta VALUES('m1', '{cle}', '{valeur}', 1)");
        directe.batch_execute(&sql).unwrap();
    };
    let fiche = json!({ "name": "Neuve", "grinder": 4, "temperature": 0, "aroma": 5, "roast": 1 });
    ranger("beanPresets", r#"[{"id":"b1","name":"Grain \ud83e","inconnu":1}]"#);
    let presets = app.post("/api/beanpresets").json(fiche.clone()).await.assert_ok().json()["presets"].clone();
    assert_eq!((&presets[0]["name"], &presets[0]["inconnu"]), (&json!("Grain "), &json!(1)));
    assert_eq!(presets[1]["id"], "b2");

    for (cle, chemin, corps) in [
        ("beanPresets", "beanpresets", fiche),
        ("beanRoasts", "beans/visual", json!({ "index": 1, "roast": 2, "image": PNG })),
    ] {
        ranger(cle, "[{");
        let refus = app.post(format!("/api/{chemin}")).json(corps).await;
        refus.assert_status(500);
        assert!(refus.json()["error"].as_str().unwrap().contains(cle));
        app.delete("/api/beanpresets?id=b1").await.assert_status(500);
    }
    app.get("/api/beans/visual/image?index=1").await.assert_status(404);
    let base = app.resolve::<Base>().await;
    assert!(base.machine("m1").metas().is_err(), "les valeurs abîmées sont restées telles quelles");
}

#[laravel::test]
async fn une_fiche_dont_la_photo_echoue_ne_change_pas() {
    let (_dossier, app, mut directe) = sur_disque();
    let panne = "CREATE TRIGGER panne BEFORE INSERT ON bean_images BEGIN SELECT RAISE(ABORT, 'panne'); END";
    directe.batch_execute(panne).unwrap();
    let fiche = json!({ "name": "Neuve", "grinder": 4, "temperature": 0, "aroma": 5, "roast": 1, "image": PNG });
    app.post("/api/beanpresets").json(fiche).await.assert_status(500);
    assert_eq!(app.get("/api/beanpresets").await.json()["presets"], json!([]));
    app.post("/api/beans/visual").json(json!({ "index": 1, "roast": 2, "image": PNG })).await.assert_status(500);
    assert_eq!(app.resolve::<Base>().await.machine("m1").meta::<Value>("beanRoasts").unwrap(), None);
}

#[laravel::test]
async fn une_ecriture_mal_formee_ne_part_jamais(app: Application) {
    let bonne = json!({ "index": 1, "name": "Grain", "grinder": 4, "temperature": 3, "aroma": 2 });
    for (champ, valeur) in [
        ("index", json!(0)),
        ("index", json!(6)),
        ("index", json!(1.5)),
        ("index", Value::Null),
        ("grinder", json!(8)),
        ("temperature", json!(6)),
        ("aroma", json!(0)),
        ("name", Value::Null),
        ("visible", json!("false")),
    ] {
        let mut fausse = bonne.clone();
        fausse[champ] = valeur;
        app.post("/api/beanadapt/save").json(fausse).await.assert_status(400);
    }
    for corps in [json!({ "action": "selectBean", "beanId": 0 }), json!({ "action": "selectBean" })] {
        app.post("/api/command").json(corps).await.assert_status(400);
    }
    for corps in [json!({}), json!([])] {
        app.post("/api/command").json(corps).await.assert_status(422);
    }
    for corps in [json!({ "from": 3, "to": 2 }), json!({ "to": 10 }), json!({ "from": -1 })] {
        app.post("/api/beanadapt/scan").json(corps).await.assert_status(400);
    }
    app.post("/api/beansystem").json(json!({ "index": 10 })).await.assert_status(400);
    // Bien formées, elles butent sur le verrou des commandes ou sur la machine.
    let choix = json!({ "action": "selectBean", "beanId": 1 });
    for (chemin, corps) in [("beanadapt/save", bonne), ("command", choix), ("beanadapt/scan", json!({}))] {
        app.post(format!("/api/{chemin}")).json(corps.clone()).await.assert_status(409);
        app.post(format!("/api/{chemin}?machine=m9")).json(corps).await.assert_status(404);
    }
}

#[laravel::test]
async fn l_affinage_et_la_composition_se_calculent_sans_machine(app: Application) {
    let tasse = json!({ "grinder": 4, "temperature": 1, "aroma": 3, "flowTime": 9, "crema": 1, "taste": 1 });
    let propose = app.post("/api/beanadapt/simulate").json(tasse).await.assert_ok().json();
    assert_eq!((&propose["grinder"], &propose["temperature"], &propose["aroma"]), (&json!(3), &json!(2), &json!(3)));
    assert_eq!(propose["notes"], json!(["grinderFiner", "tasteIgnored"]));
    app.post("/api/beanadapt/simulate").json(json!({ "grinder": 4 })).await.assert_status(400);

    let neuf = app.post("/api/beanadapt/creation").json(json!({ "melange": 2, "torrefaction": 4 })).await.json();
    assert_eq!((&neuf["grinder"], &neuf["temperature"], &neuf["aroma"]), (&json!(3), &json!(1), &json!(3)));
    app.post("/api/beanadapt/creation").json(json!({ "melange": 3, "torrefaction": 4 })).await.assert_status(400);
}
