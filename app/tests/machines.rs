//! La gestion des machines et la découverte de leur clé, contre un faux compte et un faux appareil.
#![allow(clippy::unwrap_used)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::LazyLock;

use coffeelink_store::Base;
use laravel::http::client::{self, Request};
use laravel::http::middleware::Timeout;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const CLE: &str = "Y2xlLWZpY3RpdmUtdHJvdXZlZQ==";
const MOT_DE_PASSE: &str = "mot-de-passe-fictif";
const SECRETS: [&str; 7] =
    [CLE, MOT_DE_PASSE, "cookie-fictif", "jwt-fictif", "acces-fictif", "renouvellement-fictif", "renouvellement-2"];

/// Un appareil qui ne sait dire que son numéro de série.
static APPAREIL: LazyLock<u16> = LazyLock::new(|| {
    let ecouteur = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ecouteur.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for flux in ecouteur.incoming() {
            let mut flux = flux.unwrap();
            let _ = flux.read(&mut [0; 2048]);
            let corps = r#"{"registered":1,"host_symname":"AC000W0TEST"}"#;
            let _ = write!(flux, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{corps}", corps.len());
        }
    });
    port
});

/// La première machine se joint sur le port de l'appareil simulé.
fn avec_appareil() -> Application {
    app::testing::configure().with_env("MACHINE_PORT", APPAREIL.to_string()).create()
}

fn imposee() -> Application {
    let reglages = [("MACHINE_IP", "192.0.2.1"), ("LANIP_KEY", "cle-imposee"), ("LANIP_KEY_ID", "7")];
    app::testing::configure().with_envs(reglages).create()
}

async fn machines(app: &Application) -> Value {
    app.get("/api/machines").await.json()
}

/// Rien de ce qu'un navigateur peut lire ne contient un secret.
async fn aucun_secret(app: &Application) {
    for chemin in ["/api/machines", "/api/machine", "/api/lankey", "/api/cloudsession", "/api/status", "/machines"] {
        let texte = app.get(chemin).await.text();
        for secret in SECRETS {
            assert!(!texte.contains(secret), "{secret} dans {chemin}");
        }
    }
}

#[laravel::test]
async fn ajouter_nommer_choisir_et_supprimer(app: Application) {
    app.get("/machines").await.assert_ok();
    let avant = machines(&app).await;
    assert_eq!((&avant["defaultId"], &avant["machines"][0]["ready"]), (&json!("m1"), &json!(false)));

    let ajout = app.post("/api/machines").json(json!({ "label": "  Cuisine  " })).await.json();
    assert_eq!((&ajout["machine"]["id"], &ajout["machine"]["custom"]), (&json!("m2"), &json!("Cuisine")));
    assert_eq!(ajout["probe"], Value::Null);
    // Elle existe aussitôt pour tout le reste, sans redémarrer.
    app.get("/api/beverages?machine=m2").await.assert_ok();

    let choix = app.post("/api/machines/m2").json(json!({ "makeDefault": true })).await.json();
    assert_eq!(choix["defaultId"], "m2");
    let base = app.resolve::<Base>().await;
    base.machine("m2").enregistrer_statistiques(&[(105, 7)], 5).unwrap();
    assert_eq!(app.get("/api/stats").await.json()["count"], 1, "sans précision, c'est désormais elle");

    let vide = app.post("/api/machines/m2").json(json!({ "label": " " })).await.json();
    assert_eq!((&vide["machine"]["custom"], &vide["machine"]["label"]), (&Value::Null, &json!("m2")));
    let long = app.post("/api/machines/m2").json(json!({ "label": "é".repeat(80) })).await.json();
    assert_eq!(long["machine"]["custom"].as_str().unwrap().chars().count(), 60);

    let retrait = app.delete("/api/machines/m2").await.json();
    assert_eq!((&retrait["removed"], &retrait["defaultId"]), (&json!(true), &json!("m1")));
    app.get("/api/beverages?machine=m2").await.assert_status(404);
    assert!(base.machine("m2").statistiques().unwrap().is_empty());
    // Un onglet resté ouvert ne doit jamais retomber sur une autre machine.
    assert_eq!(app.post("/api/machines").json(json!({})).await.json()["machine"]["id"], "m3");
}

#[laravel::test]
async fn une_machine_inconnue_ou_une_adresse_douteuse_est_refusee(app: Application) {
    for reponse in [
        app.post("/api/machines/m9").json(json!({ "label": "x" })).await,
        app.delete("/api/machines/m9").await,
        app.get("/api/machine?machine=m9").await,
        app.post("/api/machine?machine=m9").json(json!({ "ip": "192.0.2.1" })).await,
        app.delete("/api/machine?machine=m9").await,
        app.get("/api/lankey?machine=m9").await,
        app.post("/api/lankey?machine=m9").json(json!({})).await,
        app.delete("/api/lankey?machine=m9").await,
    ] {
        reponse.assert_status(404);
        assert_eq!(reponse.json()["unknownMachine"], true);
    }
    for ip in ["http://192.0.2.1", "192.0.2.1:80", "cafe/x", "-x", "a b"] {
        app.post("/api/machine").json(json!({ "ip": ip })).await.assert_status(400);
        app.post("/api/machines").json(json!({ "ip": ip })).await.assert_status(400);
    }
    app.post("/api/machine").json(json!({})).await.assert_status(400);
    assert_eq!(machines(&app).await["machines"].as_array().unwrap().len(), 1, "un refus n'ajoute rien");
}

#[laravel::test(app = avec_appareil)]
async fn une_adresse_enregistree_est_testee_aussitot(app: Application) {
    let r = app.post("/api/machine").json(json!({ "ip": "127.0.0.1" })).await.json();
    let attendu = json!({ "reachable": true, "isMachine": true, "status": 200, "error": null });
    assert_eq!((&r["probe"], &r["dsn"], &r["changed"]), (&attendu, &json!("AC000W0TEST"), &json!(true)));
    assert_eq!(app.post("/api/machine").json(json!({ "ip": "127.0.0.1" })).await.json()["changed"], false);

    // Une première adresse garde le numéro connu ; une autre peut être un autre appareil.
    let oubli = app.delete("/api/machine").await.json();
    assert_eq!((&oubli["removed"], &oubli["ip"]), (&json!(true), &Value::Null));
    assert_eq!(app.get("/api/machine").await.json()["dsn"], "AC000W0TEST");
    app.post("/api/machine").json(json!({ "ip": "127.0.0.1" })).await.assert_ok();
    let r = app.post("/api/machine").json(json!({ "ip": "inconnu.invalid" })).await.json();
    assert_eq!(
        (&r["probe"]["reachable"], &r["dsn"], &r["ip"]),
        (&json!(false), &Value::Null, &json!("inconnu.invalid"))
    );
}

/// Les services du compte, tels que la version Node.js les a relevés.
fn faux_compte() -> client::HttpFake {
    client::fake()
        .with("*/accounts.login", json!({ "errorCode": 0, "sessionInfo": { "cookieValue": "cookie-fictif" } }))
        .with("*/accounts.getJWT", json!({ "errorCode": 0, "id_token": "jwt-fictif" }))
        .with(
            "*/api/v1/token_sign_in.json",
            json!({ "access_token": "acces-fictif", "refresh_token": "renouvellement-fictif", "expires_in": 86400 }),
        )
        .with(
            "*/users/refresh_token.json",
            json!({ "access_token": "acces-fictif", "refresh_token": "renouvellement-2" }),
        )
        .with("*/apiv1/dsns/AC000W0TEST/lan.json", |requete: &Request| {
            if requete.has_header("authorization", "auth_token acces-fictif") {
                let lanip = json!({ "lanip_key": CLE, "lanip_key_id": 42, "keep_alive": 30, "status": "enable" });
                client::response().json(json!({ "lanip": lanip }))
            } else {
                client::response().status(401).json(json!({ "error": "acces-fictif refusé" }))
            }
        })
        .prevent_stray_requests()
}

#[laravel::test(app = avec_appareil)]
async fn la_cle_se_recupere_par_le_compte_sans_jamais_se_montrer(app: Application) {
    let cloud = faux_compte();
    let compte = json!({ "email": "a@b.example", "password": MOT_DE_PASSE });
    // Sans adresse, le numéro de série manque : le mot de passe n'a pas à partir.
    app.post("/api/lankey").json(compte.clone()).await.assert_status(502);
    app.post("/api/lankey").json(json!({ "email": "a@b.example" })).await.assert_status(400);
    cloud.assert_sent_count(0);

    app.post("/api/machine").json(json!({ "ip": "127.0.0.1" })).await.assert_ok();
    app.post("/api/lankey").json(json!({})).await.assert_status(400);
    cloud.assert_sent_count(0);
    let r = app.post("/api/lankey").json(compte.clone()).await.json();
    assert_eq!((&r["ok"], &r["keyId"], &r["changed"]), (&json!(true), &json!(42), &json!(true)));
    assert_eq!(r["cloudSession"], false, "rien n'est mémorisé sans le demander");
    cloud.assert_sent_count(4);
    let base = app.resolve::<Base>().await;
    assert!(base.machine("m1").cle_lan().unwrap().is_some_and(|c| c.cle == CLE && c.id == 42));
    assert_eq!(machines(&app).await["machines"][0]["ready"], true);

    // La session mémorisée remplace le mot de passe, et tourne à chaque usage.
    let mut memorise = compte;
    memorise["remember"] = json!(true);
    assert_eq!(app.post("/api/lankey").json(memorise).await.json()["cloudSession"], true);
    assert_eq!(app.post("/api/lankey").json(json!({})).await.json()["changed"], false);
    let session: Value = base.reglage("aylaRefresh").unwrap().unwrap();
    assert_eq!(session["token"], "renouvellement-2");
    aucun_secret(&app).await;
    let tout = format!("{:?}{:?}", base.machine("m1").metas().unwrap(), session);
    assert!(!tout.contains(MOT_DE_PASSE));

    assert_eq!(app.delete("/api/cloudsession").await.json(), json!({ "removed": true, "set": false }));
    let oubli = app.delete("/api/lankey").await.json();
    assert_eq!((&oubli["removed"], &oubli["set"]), (&json!(true), &json!(false)));
    assert_eq!(app.get("/api/lankey").await.json()["set"], false);
}

#[laravel::test(app = avec_appareil)]
async fn un_refus_du_compte_se_dit_sans_repeter_ce_qu_on_lui_a_confie(app: Application) {
    app.post("/api/machine").json(json!({ "ip": "127.0.0.1" })).await.assert_ok();
    let compte = json!({ "email": "a@b.example", "password": MOT_DE_PASSE });
    let login = |message: &str| json!({ "errorCode": 403_042, "errorMessage": message, "errorDetails": "" });
    {
        let _cloud = client::fake().with("*", login("invalid loginID or password")).prevent_stray_requests();
        let r = app.post("/api/lankey").json(compte.clone()).await;
        r.assert_status(502);
        assert_eq!(r.json()["error"], "accounts.login : invalid loginID or password [403042]");
    }
    {
        let _cloud = client::fake().with("*", login(&format!("bad {MOT_DE_PASSE}")));
        app.post("/api/lankey").json(compte.clone()).await.assert_status(502);
    }
    {
        let _cloud = client::fake().with("*", client::failed_connection());
        let r = app.post("/api/lankey").json(compte).await;
        assert_eq!(r.json()["error"], "accounts.login : service injoignable");
    }
    // Un mot de passe du mauvais type ne doit pas ressortir dans une erreur de forme.
    let r = app.post("/api/lankey").json(json!({ "email": "a", "password": 123_456 })).await;
    r.assert_status(400);
    assert!(!r.text().contains("123456"));
    aucun_secret(&app).await;
}

#[laravel::test(app = avec_appareil)]
async fn une_session_refusee_est_oubliee_mais_pas_sur_une_panne(app: Application) {
    app.post("/api/machine").json(json!({ "ip": "127.0.0.1" })).await.assert_ok();
    let base = app.resolve::<Base>().await;
    base.definir_reglage("aylaRefresh", &json!({ "token": "renouvellement-fictif", "at": 5 }), 5).unwrap();
    assert_eq!(app.get("/api/cloudsession").await.json()["at"], 5);
    {
        let _cloud = client::fake().with("*", client::failed_connection());
        app.post("/api/lankey").json(json!({})).await.assert_status(502);
        assert_eq!(app.get("/api/cloudsession").await.json()["set"], true);
    }
    // Un service en panne, saturé ou qui bafouille ne juge pas la session.
    let erreur = json!({ "error": "indisponible" });
    for panne in [
        client::response().status(500).json(erreur.clone()),
        client::response().status(503).body("<html>"),
        client::response().status(429).json(erreur),
        client::response().status(200).body("<html>"),
        client::response().status(200).json(json!({})),
    ] {
        let _cloud = client::fake().with("*", panne);
        app.post("/api/lankey").json(json!({})).await.assert_status(502);
        assert_eq!(app.get("/api/cloudsession").await.json()["set"], true);
    }
    let refus = client::response().status(401).json(json!({ "error": "renouvellement-fictif is not found" }));
    let _cloud = client::fake().with("*", refus);
    let r = app.post("/api/lankey").json(json!({})).await;
    r.assert_status(400);
    assert_eq!(r.json()["needsCredentials"], true);
    assert_eq!(app.get("/api/cloudsession").await.json()["set"], false);
    aucun_secret(&app).await;
}

/// Une machine qui met plus de temps à répondre que n'en ont les requêtes ordinaires.
fn lente() -> Application {
    let ecouteur = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = ecouteur.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for flux in ecouteur.incoming() {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            drop(flux);
        }
    });
    let app = app::testing::configure().with_env("MACHINE_PORT", port.to_string());
    app.with_middleware(|middleware, _| {
        middleware.append(Timeout::after(500.milliseconds()));
    })
    .create()
}

#[laravel::test(app = lente)]
async fn la_recherche_de_la_cle_a_plus_de_temps_que_le_reste(app: Application) {
    app.post("/api/machine").json(json!({ "ip": "127.0.0.1" })).await.assert_status(503);
    let r = app.post("/api/lankey").json(json!({})).await;
    r.assert_status(502);
    assert!(r.json()["error"].as_str().unwrap().contains("n'a pas répondu"));
}

#[laravel::test(app = imposee)]
async fn l_environnement_garde_le_dernier_mot(app: Application) {
    let cloud = client::fake();
    app.post("/api/machine").json(json!({ "ip": "192.0.2.9" })).await.assert_status(409);
    let compte = json!({ "email": "a@b.example", "password": MOT_DE_PASSE });
    app.post("/api/lankey").json(compte).await.assert_status(409);
    cloud.assert_sent_count(0);
    assert_eq!(app.delete("/api/machine").await.json()["ip"], "192.0.2.1");
    assert_eq!(app.delete("/api/lankey").await.json()["set"], true);

    // La dernière machine reste, vide, avec ce que l'environnement impose.
    let base = app.resolve::<Base>().await;
    base.machine("m1").enregistrer_statistiques(&[(105, 7)], 5).unwrap();
    base.definir_reglage("aylaRefresh", &json!({ "token": "x", "at": 5 }), 5).unwrap();
    let r = app.delete("/api/machines/m1").await.json();
    assert_eq!((&r["reset"], &r["cleared"]["stats"]), (&json!(true), &json!(1)));
    assert_eq!((&r["envRestored"], &r["cloudSessionForgotten"]), (&json!(["ip", "lanKey"]), &json!(true)));
    assert_eq!((&r["machine"]["id"], &r["machine"]["ip"]), (&json!("m1"), &json!("192.0.2.1")));
    assert!(base.machine("m1").statistiques().unwrap().is_empty());
}

#[laravel::test]
async fn les_doublons_et_l_ancienne_page_se_signalent(app: Application) {
    let base = app.resolve::<Base>().await;
    app.post("/api/machines").json(json!({ "label": "Bureau" })).await.assert_ok();
    for id in ["m1", "m2"] {
        base.machine(id).definir_dsn("AC000W0TEST", 5).unwrap();
    }
    let vues = machines(&app).await;
    let attendu = json!([{ "id": "m2", "label": "Bureau", "reason": "dsn" }]);
    assert_eq!(vues["machines"][0]["duplicates"], attendu);
    app.get("/cle-lan").await.assert_redirect_to("/machines");
}
