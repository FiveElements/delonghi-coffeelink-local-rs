use laravel::testing::prelude::*;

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
