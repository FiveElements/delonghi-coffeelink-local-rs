#![allow(clippy::unwrap_used)]

use std::fs;
use std::net::TcpListener;

use app::testing::configure;
use coffeelink_store::Base;
use diesel::connection::SimpleConnection as _;
use diesel::prelude::*;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// La réponse entière : rien d'autre ne doit y entrer, ni cause, ni adresse, ni nom.
fn attendu(port: bool, base: bool) -> Value {
    json!({
        "status": if port && base { "ok" } else { "degraded" },
        "checks": { "devicePort": port, "database": base, "recorder": true },
    })
}

#[laravel::test]
async fn sans_machine_le_serveur_est_sain_une_fois_son_port_ouvert() {
    let app = configure().with_envs([("COFFEELINK_DEVICE_PORT", "0")]).create();
    let avant = app.get("/api/health").await;
    avant.assert_status(503);
    assert_eq!(avant.json(), attendu(false, true));
    app.get("/up").await.assert_ok();

    app.tick("port-machine").await.unwrap();
    let apres = app.get("/api/health").await;
    apres.assert_ok();
    assert_eq!(apres.json(), attendu(true, true));
}

#[laravel::test]
async fn une_machine_injoignable_est_normale() {
    let app = configure()
        .with_envs([
            ("COFFEELINK_DEVICE_PORT", "0"),
            ("COFFEELINK_SERVER_IP", "127.0.0.1"),
            ("MACHINE_IP", "127.0.0.1"),
            ("MACHINE_PORT", "9"),
            ("LANIP_KEY", "Y2xlLWZpY3RpdmU="),
            ("LANIP_KEY_ID", "42"),
        ])
        .create();
    app.tick("port-machine").await.unwrap();
    app.post("/api/ecoute").await.assert_ok();
    assert_eq!(app.get("/api/system").await.json()["local"]["reachable"], false);
    let reponse = app.get("/api/health").await;
    reponse.assert_ok();
    assert_eq!(reponse.json(), attendu(true, true));
}

#[laravel::test]
async fn un_port_pris_se_dit_puis_se_retablit_seul() {
    let occupant = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = occupant.local_addr().unwrap().port().to_string();
    let app = configure().with_envs([("COFFEELINK_DEVICE_PORT", port.as_str())]).create();
    assert!(app.tick("port-machine").await.is_err());
    let reponse = app.get("/api/health").await;
    reponse.assert_status(503);
    assert_eq!(reponse.json(), attendu(false, true));

    drop(occupant);
    app.tick("port-machine").await.unwrap();
    app.get("/api/health").await.assert_ok();
}

#[laravel::test]
async fn une_base_illisible_se_dit() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("lan-server.db");
    let chemin = chemin.to_str().unwrap();
    let app = configure().with_envs([("COFFEELINK_DEVICE_PORT", "0"), ("DATABASE_FILE", chemin)]).create();
    app.tick("port-machine").await.unwrap();
    app.get("/api/health").await.assert_ok();

    SqliteConnection::establish(chemin).unwrap().batch_execute("DROP TABLE machines").unwrap();
    let reponse = app.get("/api/health").await;
    reponse.assert_status(503);
    assert_eq!(reponse.json(), attendu(true, false));
}

#[laravel::test]
async fn une_mise_a_jour_copie_la_base_et_un_echec_n_empeche_pas_de_demarrer() {
    for possible in [true, false] {
        let dossier = tempfile::tempdir().unwrap();
        let chemin = dossier.path().join("lan-server.db");
        Base::ouvrir(&chemin).unwrap().machine("m1").definir_meta("activeProfile", &json!({ "id": 3 }), 1).unwrap();
        fs::write(dossier.path().join("lan-server.db.version"), "0.0.1").unwrap();
        let sauvegardes = dossier.path().join("sauvegardes");
        if !possible {
            fs::write(&sauvegardes, "").unwrap();
        }
        let app = configure().with_envs([("DATABASE_FILE", chemin.to_str().unwrap())]).create();
        app.get("/systeme").await.assert_ok();
        let copies = fs::read_dir(&sauvegardes).map(Iterator::count);
        assert_eq!(copies.ok(), possible.then_some(1));
        let retenue = fs::read_to_string(dossier.path().join("lan-server.db.version")).unwrap();
        assert_eq!(retenue, if possible { env!("CARGO_PKG_VERSION") } else { "0.0.1" });
    }
}
