#![allow(clippy::unwrap_used)]

use coffeelink_store::Base;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn la_page_et_l_etat_repondent(app: Application) {
    app.get("/").await.assert_ok();
    app.get("/api/status").await.assert_ok();
}

#[laravel::test]
async fn l_ecoute_est_refusee_sans_reglages(app: Application) {
    app.post("/api/ecoute").await.assert_status(409);
    app.post("/api/ecoute?machine=m1").await.assert_status(409);
}

#[laravel::test]
async fn une_machine_inconnue_est_refusee(app: Application) {
    app.post("/api/ecoute?machine=m9").await.assert_status(404);
    app.delete("/api/ecoute?machine=m9").await.assert_status(404);
}

#[laravel::test]
async fn un_autre_site_ne_peut_rien_faire(app: Application) {
    app.post("/api/ecoute").header("origin", "http://pirate.example").await.assert_forbidden();
    app.get("/api/status").header("host", "pirate.example").await.assert_forbidden();
    app.get("/").header("host", "pirate.example").await.assert_forbidden();
    app.get("/api/status")
        .header("origin", "http://pirate.example")
        .await
        .assert_header_missing("access-control-allow-origin");
}

#[laravel::test]
async fn les_compteurs_enregistres_se_lisent_par_machine(app: Application) {
    let base = app.resolve::<Base>().await;
    base.machine("m1").enregistrer_statistiques(&[(105, 7), (3000, 9105)], 5).unwrap();
    let reponse = app.get("/api/stats").await;
    reponse.assert_ok();
    let corps = reponse.json();
    assert_eq!(corps["stats"], json!({ "105": 7, "3000": 9105 }));
    assert_eq!((&corps["readAt"]["105"], &corps["count"]), (&json!(5), &json!(2)));
    assert_eq!(corps["ranges"]["known"][0], json!([100, 10]));
    app.get("/api/stats?machine=m9").await.assert_status(404);
}

#[laravel::test]
async fn une_demande_de_compteurs_mal_formee_ne_part_jamais(app: Application) {
    for corps in [
        json!({}),
        json!({ "ids": [] }),
        json!({ "ids": vec![100; 41] }),
        json!({ "from": 100, "qty": 0 }),
        json!({ "from": 100, "qty": 41 }),
        json!({ "ids": [100], "from": 100 }),
        json!({ "ranges": vec![[100, 10]; 13] }),
        json!({ "ranges": [[100]] }),
        json!({ "ranges": [[100, 300]] }),
    ] {
        app.post("/api/stats").json(corps).await.assert_status(400);
    }
    app.post("/api/stats").json(json!({ "ids": [70_000] })).await.assert_status(422);
    // Bien formées, elles ne butent plus que sur la machine.
    for corps in [json!({ "ids": [105, 106] }), json!({ "from": 100, "qty": 40 }), json!({ "ranges": [[100, 10]] })] {
        app.post("/api/stats").json(corps.clone()).await.assert_status(409);
        app.post("/api/stats?machine=m9").json(corps).await.assert_status(404);
    }
}

#[laravel::test]
async fn les_erreurs_du_framework_disent_aussi_error(app: Application) {
    for (reponse, statut) in [
        (app.post("/api/stats").json(json!({ "ids": [70_000] })).await, 422),
        (app.post("/api/beanadapt/save").json(json!({ "name": "x".repeat(70_000) })).await, 413),
        (app.get("/api/inconnue").await, 404),
    ] {
        reponse.assert_status(statut);
        let corps = reponse.json();
        assert!(corps["message"].as_str().is_some_and(|m| !m.is_empty()));
        assert_eq!(corps["error"], corps["message"]);
        assert_eq!(corps["errors"].is_object(), statut == 422);
    }
    let page = app.get("/inconnue").await;
    assert!(page.header("content-type").unwrap().starts_with("text/html"), "les pages gardent la leur");
}
