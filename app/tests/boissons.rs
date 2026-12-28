#![allow(clippy::unwrap_used)]

use coffeelink_core::recettes::decoder;
use coffeelink_store::{Base, Propriete};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Les tests disent ce qu'ils attendent du verrou, sans s'en remettre au réglage par défaut.
fn commandes_refusees() -> Application {
    app::testing::configure().with_env("COFFEELINK_COMMANDES", "false").create()
}

fn commandes_permises() -> Application {
    app::testing::configure().with_env("COFFEELINK_COMMANDES", "true").create()
}

/// Range des propriétés telles que la machine les enverrait, prises aux vecteurs de référence.
fn ranger(base: &Base, machine: &str, props: &[(&str, &str)]) {
    for (nom, valeur) in props {
        let lue = decoder(nom, valeur).unwrap().unwrap();
        let propriete = Propriete { nom: (*nom).into(), at: 5, genre: Some(lue.genre.into()), data: lue.data };
        base.machine(machine).enregistrer_propriete(&propriete).unwrap();
    }
}

fn reference(nom: &str) -> String {
    let r: Value = serde_json::from_str(include_str!("../../fixtures/boissons.json")).unwrap();
    let cas = r["proprietes"].as_array().unwrap().iter().find(|c| c["nom"] == nom).unwrap();
    cas["valeur"].as_str().unwrap().to_owned()
}

/// Espresso : café de 20 à 180 ml, arôme de 0 à 5. Noms des profils 1 à 3, ordre du premier.
async fn remplir(app: &Application) {
    let base = app.resolve::<Base>().await;
    let (bornes, noms, ordre) =
        (reference("horodatée"), reference("d034_profiles_1_3"), reference("d261_1_rec_priority"));
    ranger(
        &base,
        "m1",
        &[("d001_rec_espresso", &bornes), ("d034_profiles_1_3", &noms), ("d261_1_rec_priority", &ordre)],
    );
}

#[laravel::test]
async fn les_boissons_lues_se_rendent_avec_leurs_bornes(app: Application) {
    app.get("/boissons").await.assert_ok();
    let vide = app.get("/api/beverages").await.json();
    assert_eq!((&vide["model"]["fallback"], &vide["beverages"][0]["bounds"]), (&json!(true), &Value::Null));

    remplir(&app).await;
    let corps = app.get("/api/beverages?profile=1").await.json();
    let espresso = &corps["beverages"][0];
    assert_eq!((&espresso["id"], &espresso["label"]), (&json!(1), &json!("Espresso")));
    assert_eq!(
        (&espresso["boundsProp"], &espresso["valuesProp"]),
        (&json!("d001_rec_espresso"), &json!("d039_1_rec_espresso"))
    );
    assert_eq!((&espresso["bounds"]["kind"], &espresso["bounds"]["params"][0]["max"]), (&json!("bounds"), &json!(180)));
    assert_eq!(corps["order"], json!([7, 1, 200, 230]));
    assert_eq!(corps["beverages"].as_array().unwrap().len(), 28);
    app.get("/api/beverages?profile=6").await.assert_status(400);

    let profils = app.get("/api/profiles").await.json();
    assert_eq!((&profils["profiles"][0]["name"], &profils["profiles"][0]["renamed"]), (&json!("Alix"), &json!(true)));
    assert_eq!(profils["profiles"][1]["name"], Value::Null);
    assert_eq!(profils["profiles"][0]["order"][0]["slug"], "cappuccino");
    for chemin in ["beverages", "profiles", "model", "recipes"] {
        app.get(format!("/api/{chemin}?machine=m9")).await.assert_status(404);
    }
}

#[laravel::test(app = commandes_permises)]
async fn une_commande_mal_formee_ne_part_jamais(app: Application) {
    remplir(&app).await;
    let preparer = |params: Value| json!({ "action": "dispense", "beverageId": 1, "profileId": 1, "params": params });
    for corps in [
        json!({ "action": "danser" }),
        json!({ "action": "dispense" }),
        json!({ "action": "dispense", "beverageId": 1 }),
        json!({ "action": "dispense", "beverageId": 99, "profileId": 1 }),
        json!({ "action": "dispense", "beverageId": 1, "profileId": 0 }),
        json!({ "action": "dispense", "beverageId": 1, "profileId": 6 }),
        json!({ "action": "selectProfile" }),
        json!({ "action": "selectProfile", "profileId": 6 }),
        preparer(json!([{ "id": 1, "value": 19 }])),
        preparer(json!([{ "id": 1, "value": 181 }])),
        preparer(json!([{ "id": 9, "value": 60 }])),
        preparer(json!([{ "id": 1, "value": 40 }, { "id": 1, "value": 40 }])),
        // Bornes jamais lues.
        json!({ "action": "dispense", "beverageId": 2, "profileId": 1, "params": [{ "id": 1, "value": 100 }] }),
    ] {
        app.post("/api/command").json(corps.clone()).await.assert_status(400);
    }
    for corps in [
        json!({}),
        preparer(json!([{ "id": 1, "value": -1 }])),
        preparer(json!([{ "id": 1 }])),
        preparer(json!([{ "id": 1, "value": 40.5 }])),
    ] {
        app.post("/api/command").json(corps.clone()).await.assert_status(422);
    }
    app.post("/api/command").json(json!({ "action": "dispense", "recipeId": "aucune" })).await.assert_status(404);
}

#[laravel::test(app = commandes_refusees)]
async fn en_lecture_seule_aucune_commande_n_est_acceptee(app: Application) {
    remplir(&app).await;
    for corps in [
        json!({ "action": "stop" }),
        json!({ "action": "on" }),
        json!({ "action": "off" }),
        json!({ "action": "selectProfile", "profileId": 2 }),
        json!({ "action": "dispense", "beverageId": 1, "profileId": 1, "params": [{ "id": 1, "value": 40 }] }),
    ] {
        let reponse = app.post("/api/command").json(corps.clone()).await;
        reponse.assert_status(409);
        assert!(reponse.json()["error"].as_str().unwrap().contains("COFFEELINK_COMMANDES"), "{corps}");
        app.post("/api/command?machine=m9").json(corps).await.assert_status(404);
    }
    assert_eq!(app.get("/api/profiles").await.json()["active"], Value::Null, "un refus ne change pas le profil retenu");
}

#[laravel::test]
async fn une_recette_se_cree_se_modifie_et_se_supprime(app: Application) {
    remplir(&app).await;
    let recette = |cafe: u16| json!({ "id": "r1", "name": "Matin", "beverageId": 1, "profileId": 2, "params": [{ "id": 1, "value": cafe }] });
    app.post("/api/recipes").json(recette(35)).await.assert_ok();
    let corps = app.post("/api/recipes").json(recette(45)).await.json();
    assert_eq!(corps["recipes"].as_array().unwrap().len(), 1);
    let vue = &corps["recipes"][0];
    assert_eq!(
        (&vue["recipe"]["name"], &vue["recipe"]["params"]),
        (&json!("Matin"), &json!([{ "id": 1, "value": 45 }]))
    );
    assert_eq!((&vue["recipe"]["apercu"]["slug"], &vue["beverage"]["id"]), (&json!("espresso"), &json!(1)));

    // Elle bute sur la machine, pas sur son contenu.
    app.post("/api/command").json(json!({ "action": "dispense", "recipeId": "r1" })).await.assert_status(409);
    app.post("/api/recipes").json(recette(500)).await.assert_status(400);
    for (champ, valeur) in
        [("id", json!("")), ("name", json!("  ")), ("beverageId", json!(99)), ("profileId", json!(9))]
    {
        let mut fausse = recette(40);
        fausse[champ] = valeur;
        app.post("/api/recipes").json(fausse).await.assert_status(400);
    }
    app.post("/api/recipes?machine=m9").json(recette(40)).await.assert_status(404);
    app.delete("/api/recipes").await.assert_status(400);
    assert_eq!(app.delete("/api/recipes?id=r1").await.json(), json!({ "recipes": [] }));
}

#[laravel::test]
async fn une_recette_rangee_est_revue_avant_de_partir(app: Application) {
    remplir(&app).await;
    let base = app.resolve::<Base>().await;
    for (id, params) in [("hors", json!([{ "id": 1, "value": 900 }])), ("abimee", json!([{ "id": 1, "value": null }]))]
    {
        let Value::Object(data) = json!({ "id": id, "name": id, "beverageId": 1, "profileId": 1, "params": params })
        else {
            unreachable!()
        };
        base.machine("m1").enregistrer_recette(&coffeelink_store::Recette { id: id.into(), at: 1, data }).unwrap();
        app.post("/api/command").json(json!({ "action": "dispense", "recipeId": id })).await.assert_status(400);
    }
    app.get("/api/recipes").await.assert_ok();
}

#[laravel::test]
async fn une_lecture_mal_formee_est_refusee(app: Application) {
    for (chemin, corps) in [
        ("beverages/import", json!({ "what": "tout" })),
        ("beverages/import", json!({ "profileId": 6 })),
        ("beverages/import", json!({ "beverageIds": [99] })),
        ("profiles/import", json!({ "what": "tout" })),
    ] {
        app.post(format!("/api/{chemin}")).json(corps).await.assert_status(400);
    }
    // Bien formées, elles ne butent plus que sur la machine.
    for chemin in ["beverages/import", "profiles/import", "model", "readall"] {
        app.post(format!("/api/{chemin}")).json(json!({})).await.assert_status(409);
        app.post(format!("/api/{chemin}?machine=m9")).json(json!({})).await.assert_status(404);
    }
}
