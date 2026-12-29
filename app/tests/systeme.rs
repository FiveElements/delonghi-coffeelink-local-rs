#![allow(clippy::unwrap_used)]

use coffeelink_store::{Base, Propriete};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const CLE: &str = "Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=";

fn ranger(base: &Base, nom: &str, genre: &str, data: Value) {
    let data = serde_json::from_value(data).unwrap();
    base.machine("m1")
        .enregistrer_propriete(&Propriete { nom: nom.into(), at: 7, genre: Some(genre.into()), data })
        .unwrap();
}

#[laravel::test]
async fn les_pages_repondent(app: Application) {
    app.get("/statistiques").await.assert_ok();
    app.get("/systeme").await.assert_ok();
}

#[laravel::test]
async fn les_compteurs_disent_leur_sens_et_leur_unite(app: Application) {
    let vide = app.get("/api/stats").await.json();
    assert_eq!((&vide["scan"], &vide["sync"], &vide["named"]), (&Value::Null, &Value::Null, &json!([])));
    assert_eq!(vide["namedScopes"], json!({ "app": 14, "tous": 40 }));

    let base = app.resolve::<Base>().await;
    base.machine("m1").enregistrer_statistiques(&[(101, 5), (106, 2_469_000)], 5).unwrap();
    ranger(&base, "d553_water_tot_qty", "counter", json!({ "value": 3000, "breakdown": null, "brut": "3000" }));
    ranger(&base, "d719_id22_tea", "counter", json!({ "absent": true }));
    ranger(&base, "d260_beansystem_sync_par", "beanSync", json!({ "selected": 2, "mots": [0, 0, 6500, 0, 2, 9] }));
    let corps = app.get("/api/stats").await.json();
    assert_eq!(
        corps["known"],
        json!([{ "id": 106, "key": "waterLitres", "raw": 2_469_000, "value": 1234.5, "unit": "L", "at": 5 }])
    );
    let (the, eau) = (&corps["named"][0], &corps["named"][1]);
    assert_eq!((&the["label"], &the["absent"], &the["value"]), (&json!("Thé"), &json!(true), &Value::Null));
    assert_eq!((&eau["value"], &eau["raw"], &eau["unit"]), (&json!(1.5), &json!(3000), &json!("L")));
    let ecoulement = json!({ "id": 502, "rang": 2, "value": 6500, "key": "flowMs", "unit": "ms" });
    assert_eq!(corps["sync"]["words"][2], ecoulement);
}

#[laravel::test]
async fn les_compteurs_nommes_absents_ne_sont_pas_redemandes(app: Application) {
    app.post("/api/stats").json(json!({ "named": "autre" })).await.assert_status(400);
    app.post("/api/stats").json(json!({ "named": "app", "ids": [105] })).await.assert_status(400);
    app.post("/api/stats?machine=m9").json(json!({ "named": "app" })).await.assert_status(404);
    app.post("/api/stats").json(json!({ "named": "app" })).await.assert_status(409);
    let base = app.resolve::<Base>().await;
    for nom in coffeelink_core::compteurs::portee("app").unwrap() {
        ranger(&base, nom, "counter", json!({ "absent": true }));
    }
    let reponse = app.post("/api/stats").json(json!({ "named": "app" })).await;
    reponse.assert_ok();
    assert_eq!(reponse.json()["empty"], true);
}

#[laravel::test]
async fn les_sommes_disent_ce_qui_a_change(app: Application) {
    assert_eq!(app.get("/api/checksums").await.json()["stale"], Value::Null);
    let base = app.resolve::<Base>().await;
    for (noms, at) in [(1, 5), (2, 6)] {
        let releve = json!({ "size": 1, "profiles": { "1": 9 }, "customRecipes": 3, "names": noms, "hex": "" });
        base.machine("m1").enregistrer_sommes(&serde_json::from_value(releve).unwrap(), at).unwrap();
    }
    let corps = app.get("/api/checksums").await.json();
    assert_eq!((&corps["changed"], &corps["previous"]["at"]), (&json!(["noms"]), &json!(5)));
    assert_eq!(corps["stale"], json!({ "names": null, "customRecipes": null, "profiles": { "1": null } }));
    app.post("/api/checksums").await.assert_status(409);
    app.post("/api/checksums?machine=m9").await.assert_status(404);
}

#[laravel::test]
async fn la_fiche_ne_contient_aucun_secret() {
    let app = app::testing::configure().with_envs([("LANIP_KEY", CLE), ("LANIP_KEY_ID", "42")]).create();
    let reponse = app.get("/api/system").await;
    reponse.assert_ok();
    let corps = reponse.json();
    assert!(!corps.to_string().contains(CLE));
    let cle = json!([true, 42, "LANIP_KEY (environnement)"]);
    let p = &corps["protocol"];
    assert_eq!(json!([p["lanKeySet"], p["lanKeyId"], p["lanKeySource"]]), cle);
    assert_eq!((&corps["local"]["reachable"], &corps["model"]["fallback"]), (&json!(false), &json!(true)));
    assert_eq!((&corps["storage"]["schemaVersion"], &corps["storage"]["synchronous"]), (&json!(4), &json!(2)));
    assert_eq!(corps["storage"]["perMachine"]["m1"]["props"], 0);
    assert_eq!(corps["server"]["version"], env!("CARGO_PKG_VERSION"));
    app.get("/api/system?machine=m9").await.assert_status(404);
    let ota = app.get("/api/ota").await.json();
    assert_eq!((&ota["last"], &ota["lanRequests"]), (&Value::Null, &json!([])));
}

#[laravel::test]
async fn une_lecture_mal_nommee_ne_part_jamais(app: Application) {
    for props in [json!([]), json!(["d001&x=1"]), json!(["é"]), json!(["a".repeat(65)]), json!(vec!["a"; 65])] {
        app.post("/api/read").json(json!({ "props": props })).await.assert_status(400);
    }
    app.post("/api/read").json(json!({ "props": ["d270_serialnumber"] })).await.assert_status(409);
    app.post("/api/presence").await.assert_status(409);
    app.post("/api/presence").json(json!({ "force": true })).await.assert_status(409);
}

#[laravel::test]
async fn vider_un_journal_exige_de_le_nommer(app: Application) {
    app.delete("/api/journal").await.assert_status(400);
    app.delete("/api/journal?source=autre").await.assert_status(400);
    for source in ["machine", "apps"] {
        assert_eq!(app.delete(format!("/api/journal?source={source}")).await.json()["efface"], 0);
    }
    let journal = app.get("/api/journal?depuis=abc").await.json();
    assert_eq!((&journal["complet"], &journal["lignes"]), (&json!(true), &json!([])));
}
