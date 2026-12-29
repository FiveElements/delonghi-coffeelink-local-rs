//! Les écritures persistantes : ce qui est refusé avant d'atteindre la machine.
#![allow(clippy::unwrap_used)]

use coffeelink_core::ecam::valeur_datapoint;
use coffeelink_core::recettes::decoder;
use coffeelink_store::{Base, Propriete, Recette};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Assez de réglages pour joindre une machine qui n'existe pas : rien n'écoute sur ce port.
fn joignable() -> Application {
    let app = app::testing::configure().with_env("COFFEELINK_COMMANDES", "true");
    let app = app.with_env("COFFEELINK_SERVER_IP", "127.0.0.1").with_env("COFFEELINK_DEVICE_PORT", "0");
    let app = app.with_env("MACHINE_IP", "127.0.0.1").with_env("MACHINE_PORT", "1");
    app.with_env("LANIP_KEY", "Y2xl").with_env("LANIP_KEY_ID", "1").create()
}

fn commandes_refusees() -> Application {
    app::testing::configure().with_env("COFFEELINK_COMMANDES", "false").create()
}

fn maintenant() -> i64 {
    let ecoule = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    ecoule.as_millis().try_into().unwrap()
}

fn trame(commande: u8, corps: &[u8]) -> String {
    let mut t = vec![0xd0, u8::try_from(corps.len() + 5).unwrap(), commande, 0xf0];
    t.extend(corps);
    t.extend([0, 0]);
    let fin = t.len() - 2;
    let crc = coffeelink_core::ecam::crc(&t).to_be_bytes();
    t[fin..].copy_from_slice(&crc);
    valeur_datapoint(&t, 0)
}

/// Le modèle, les bornes de l'espresso et du premier emplacement, son nom et son dessin.
async fn remplir(app: &Application) -> Inject<Base> {
    let base = app.resolve::<Base>().await;
    let m = base.machine("m1");
    m.definir_meta("model", &json!({ "key": "17055" }), 1).unwrap();
    m.noter_reglages(&[(63, 0x14)], "propriété", maintenant()).unwrap();
    let mut nom = [0; 23];
    nom[..2].copy_from_slice(&[1, 1]);
    nom[2..6].copy_from_slice(&[0, b'A', 0, b'b']);
    nom[22] = 7;
    let espresso = [1, 1, 0, 20, 0, 40, 0, 180, 2, 1, 3, 5];
    let perso = [
        230, 1, 0, 20, 0, 0, 0, 180, 2, 0, 9, 5, 4, 0, 0, 0, 9, 0, 50, 0, 0, 1, 44, 12, 0, 0, 1, 24, 0, 1, 1, 25, 0, 1,
        1, 28, 0, 2, 4,
    ];
    for (nom, valeur) in [
        ("d001_rec_espresso", trame(0xb0, &espresso)),
        ("d028_rec_custom_1", trame(0xb0, &perso)),
        ("d036_recipe_custom_name_1_3", trame(0xaa, &nom)),
    ] {
        let lue = decoder(nom, &valeur).unwrap().unwrap();
        let p = Propriete { nom: nom.into(), at: 5, genre: Some(lue.genre.into()), data: lue.data };
        m.enregistrer_propriete(&p).unwrap();
    }
    for (id, nom, params) in [
        ("bonne", "Matin", json!([[1, 40], [2, 3], [4, 0]])),
        ("longue", "Matin très doux", json!([[1, 40], [2, 3], [4, 0]])),
        ("eau", "Eau", json!([[15, 200]])),
        ("incomplete", "Moitié", json!([[1, 40], [2, 3], [4, 0], [9, 100]])),
        ("forte", "Forte", json!([[1, 240], [2, 3], [4, 0]])),
    ] {
        let params: Vec<_> = params.as_array().unwrap().iter().map(|c| json!({ "id": c[0], "value": c[1] })).collect();
        let Value::Object(data) =
            json!({ "id": id, "name": nom, "beverageId": 1, "profileId": 2, "params": params, "icon": null })
        else {
            unreachable!()
        };
        m.enregistrer_recette(&Recette { id: id.into(), at: 1, data }).unwrap();
    }
    base
}

async fn ouvrir_port(app: &Application) {
    app.resolve::<coffeelink_runtime::Runtime>().await.demarrer().await.unwrap();
}

/// Tout ce qui est bien formé, et les premiers octets de la trame qui part.
fn acceptees() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        (
            "profiles/name",
            json!({ "kind": "profile", "index": 5, "name": "Alix", "icon": 3 }),
            "0d 1c a5 f0 05 05 00 41",
        ),
        ("profiles/name", json!({ "kind": "custom", "index": 1, "name": "Alix" }), "0d 1c ab f0 01 01 00 41"),
        ("profiles/favorites", json!({ "profileId": 2, "beverageIds": [7, 1, 0] }), "0d 12 ad f0 02 07 01 00"),
        ("settings/write", json!({ "cle": "autoOff", "value": 3 }), "0d 0b 90 0f 00 3e 00 00 00 03"),
        (
            "command",
            json!({ "action": "saveToProfile", "beverageId": 1, "profileId": 2, "params": [{ "id": 1, "value": 40 }] }),
            "0d 0b 83 f0 01 00 01 00 28 09",
        ),
        ("command", json!({ "action": "transferToSlot", "recipeId": "bonne", "slot": 1 }), ""),
    ]
}

#[laravel::test(app = joignable)]
async fn une_ecriture_bien_formee_est_mise_en_file_et_suivie_d_une_relecture(app: Application) {
    remplir(&app).await;
    ouvrir_port(&app).await;
    for (i, (chemin, corps, octets)) in acceptees().into_iter().enumerate() {
        let reponse = app.post(format!("/api/{chemin}")).json(corps.clone()).await;
        reponse.assert_ok();
        let r = reponse.json();
        assert!(r["frameHex"].as_str().unwrap_or_default().starts_with(octets), "{corps} : {r}");
        let etat = app.get("/api/status").await.json();
        assert_eq!(etat["machines"][0]["file"]["total"], 2 * (i + 1), "{corps}");
    }
    let reglages = app.get("/api/settings").await.json();
    assert_eq!(reglages["reglages"][2]["source"], "écrit (non relu)");
    // L'octet des options peut dépendre de l'écriture en cours.
    let option = json!({ "cle": "buzzer", "on": false });
    app.post("/api/settings/write").json(option).await.assert_status(409);
}

#[laravel::test(app = joignable)]
async fn une_recette_modifiee_ailleurs_ne_part_pas(app: Application) {
    remplir(&app).await;
    ouvrir_port(&app).await;
    let recettes = app.get("/api/recipes").await.json();
    let montree = recettes["recipes"].as_array().unwrap().iter().find(|r| r["recipe"]["id"] == "bonne").unwrap();
    let at = montree["recipe"]["updatedAt"].as_i64().unwrap();
    for action in ["dispense", "transferToSlot"] {
        let demande = |vue: i64| json!({ "action": action, "recipeId": "bonne", "slot": 1, "recipeUpdatedAt": vue });
        let refus = app.post("/api/command").json(demande(at - 1)).await;
        refus.assert_status(409);
        assert!(refus.json()["error"].as_str().unwrap().contains("modifiée ailleurs"), "{action}");
        let corps = app.post("/api/command").json(demande(at)).await.json();
        assert!(!corps["error"].as_str().unwrap_or_default().contains("modifiée ailleurs"), "{corps}");
    }
}

#[laravel::test(app = joignable)]
async fn un_flat_white_sans_reglage_garde_le_lait_d_abord(app: Application) {
    remplir(&app).await;
    ouvrir_port(&app).await;
    let corps = json!({ "action": "dispense", "beverageId": 10, "profileId": 1 });
    let r = app.post("/api/command").json(corps).await.json();
    assert!(r["frameHex"].as_str().unwrap().starts_with("0d 08 83 f0 0a 01 06"), "{r}");
}

#[laravel::test(app = joignable)]
async fn une_option_ne_change_que_son_bit(app: Application) {
    remplir(&app).await;
    ouvrir_port(&app).await;
    let r = app.post("/api/settings/write").json(json!({ "cle": "buzzer", "on": false })).await.json();
    assert_eq!((&r["addr"], &r["value"]), (&json!(63), &json!(0x10)));
}

#[laravel::test(app = joignable)]
async fn une_ecriture_douteuse_ne_part_jamais(app: Application) {
    remplir(&app).await;
    ouvrir_port(&app).await;
    let enregistrer = |id: u8, profil: u8, params: Value| json!({ "action": "saveToProfile", "beverageId": id, "profileId": profil, "params": params });
    let transferer = |recette: &str, slot: u8| json!({ "action": "transferToSlot", "recipeId": recette, "slot": slot });
    let nommer = |kind: &str, index: u8, nom: &str| json!({ "kind": kind, "index": index, "name": nom, "icon": 1 });
    let ordre = |profil: u8, ids: &[u8]| json!({ "profileId": profil, "beverageIds": ids });
    for (chemin, corps, statut) in [
        ("profiles/name", nommer("profile", 0, "x"), 400),
        ("profiles/name", nommer("profile", 6, "x"), 400),
        ("profiles/name", nommer("custom", 7, "x"), 400),
        ("profiles/name", nommer("autre", 1, "x"), 400),
        ("profiles/name", nommer("profile", 1, "onze-lettre"), 400),
        ("profiles/name", nommer("profile", 1, "  "), 400),
        ("profiles/name", json!({ "index": 1, "name": "x" }), 409),
        ("profiles/name", json!({ "index": 1, "name": "x", "icon": 256 }), 422),
        ("profiles/favorites", ordre(6, &[1]), 400),
        ("profiles/favorites", ordre(1, &[99]), 400),
        ("profiles/favorites", ordre(1, &[1, 1]), 400),
        ("profiles/favorites", ordre(1, &[]), 400),
        ("profiles/favorites", ordre(1, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13]), 400),
        ("settings/write", json!({ "cle": "waterHardness", "value": 5 }), 400),
        ("settings/write", json!({ "cle": "waterHardness" }), 400),
        ("settings/write", json!({ "cle": "cupWarmer", "on": true }), 400),
        ("settings/write", json!({ "cle": "autoStartHour", "value": 7 }), 400),
        ("settings/write", json!({ "cle": "userConf", "value": 0 }), 400),
        ("settings/write", json!({ "cle": "buzzer" }), 400),
        ("settings/write", json!({ "cle": "autre", "value": 1 }), 400),
        ("settings/write", json!({ "cle": "autoOff", "value": 1.5 }), 422),
        ("monitormode", json!({ "mode": 3 }), 400),
        ("command", enregistrer(1, 2, json!([])), 400),
        ("command", enregistrer(1, 6, json!([{ "id": 1, "value": 40 }])), 400),
        ("command", enregistrer(99, 1, json!([{ "id": 1, "value": 40 }])), 400),
        ("command", enregistrer(1, 1, json!([{ "id": 1, "value": 181 }])), 400),
        ("command", enregistrer(2, 1, json!([{ "id": 1, "value": 100 }])), 409),
        ("command", json!({ "action": "saveToProfile", "params": [{ "id": 1, "value": 40 }] }), 400),
        ("command", transferer("aucune", 1), 404),
        ("command", transferer("bonne", 7), 400),
        ("command", transferer("longue", 1), 400),
        ("command", transferer("eau", 1), 409),
        ("command", transferer("incomplete", 1), 409),
        ("command", transferer("forte", 1), 409),
        // Ses bornes n'ont pas été lues.
        ("command", transferer("bonne", 2), 409),
    ] {
        let reponse = app.post(format!("/api/{chemin}")).json(corps.clone()).await;
        assert_eq!(reponse.status(), statut, "{chemin} {corps} : {}", reponse.text());
    }
    assert_eq!(app.get("/api/status").await.json()["machines"][0]["file"]["total"], 0);
}

#[laravel::test(app = joignable)]
async fn sans_modele_connu_rien_ne_s_ecrit(app: Application) {
    let base = remplir(&app).await;
    base.machine("m1").effacer_meta("model").unwrap();
    ouvrir_port(&app).await;
    for (chemin, corps, _) in acceptees() {
        let reponse = app.post(format!("/api/{chemin}")).json(corps.clone()).await;
        reponse.assert_status(409);
        assert_eq!(reponse.json()["needsRead"], true, "{corps}");
    }
}

#[laravel::test(app = commandes_refusees)]
async fn en_lecture_seule_rien_ne_s_ecrit(app: Application) {
    let base = remplir(&app).await;
    for (chemin, corps, _) in acceptees() {
        let reponse = app.post(format!("/api/{chemin}")).json(corps.clone()).await;
        reponse.assert_status(409);
        assert!(reponse.json()["error"].as_str().unwrap().contains("COFFEELINK_COMMANDES"), "{corps}");
        app.post(format!("/api/{chemin}?machine=m9")).json(corps).await.assert_status(404);
    }
    let connus: Value = base.machine("m1").meta("reglages").unwrap().unwrap();
    assert_eq!(connus.as_object().unwrap().len(), 1, "un refus ne note rien");
}

#[laravel::test]
async fn les_pages_et_les_lectures_repondent(app: Application) {
    remplir(&app).await;
    for page in ["/profils", "/reglages"] {
        app.get(page).await.assert_ok();
    }
    let corps = app.get("/api/settings").await.json();
    assert_eq!((&corps["model"], &corps["modelName"]), (&json!("17055"), &json!("Prima Donna SOUL ECAM610.75")));
    let options = &corps["reglages"][3];
    assert_eq!(
        (&options["value"], &options["fresh"], &options["source"]),
        (&json!(20), &json!(true), &json!("propriété"))
    );
    let bits: Vec<_> = options["bits"].as_array().unwrap().iter().map(|b| json!([b["value"], b["supporte"]])).collect();
    // Le démarrage automatique est inversé : bit absent, fonction active.
    assert_eq!(
        bits,
        [json!([true, false]), json!([true, true]), json!([false, false]), json!([true, true]), json!([false, false])]
    );
    assert_eq!(corps["reglages"][4]["supporte"], false);

    let corps = app.get("/api/recipes").await.json();
    assert_eq!(corps["slots"][0], json!({ "id": 230, "slot": 1, "name": "Ab", "icon": 7 }));
    let transferts: Vec<_> = ["bonne", "eau", "incomplete", "forte"]
        .iter()
        .map(|id| {
            let r = corps["recipes"].as_array().unwrap().iter().find(|r| r["recipe"]["id"] == *id).unwrap();
            json!([r["transfert"]["emplacements"].as_array().unwrap().len(), r["transfert"]["raison"]])
        })
        .collect();
    assert_eq!(
        transferts,
        [
            json!([1, null]),
            json!([0, "hotWaterNotInCustomSlot"]),
            json!([0, "missingOption"]),
            json!([0, "outOfTarget"])
        ]
    );

    for chemin in ["settings", "monitormode"] {
        let corps = json!({ "mode": 0 });
        app.post(format!("/api/{chemin}")).json(corps.clone()).await.assert_status(409);
        app.post(format!("/api/{chemin}?machine=m9")).json(corps).await.assert_status(404);
    }
    app.get("/api/settings?machine=m9").await.assert_status(404);
}
