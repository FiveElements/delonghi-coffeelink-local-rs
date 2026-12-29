#![allow(clippy::unwrap_used)]

use coffeelink_runtime::Runtime;
use coffeelink_store::Base;
use diesel::connection::SimpleConnection as _;
use diesel::{Connection as _, SqliteConnection};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Chaque test dit ce qu'il attend du verrou, sans s'en remettre au réglage par défaut.
fn en_lecture_seule() -> Application {
    liee("false")
}

fn commandes_permises() -> Application {
    liee("true")
}

/// Une machine configurée, dont le port reste muet : ce qui est demandé attend en file.
fn liee(commandes: &str) -> Application {
    app::testing::configure()
        .with_envs([
            ("COFFEELINK_COMMANDES", commandes),
            ("COFFEELINK_SERVER_IP", "127.0.0.1"),
            ("COFFEELINK_DEVICE_PORT", "0"),
            ("MACHINE_IP", "127.0.0.1"),
            ("MACHINE_PORT", "9"),
            ("LANIP_KEY", "cle-d-essai-0000"),
            ("LANIP_KEY_ID", "1"),
        ])
        .create()
}

async fn creer(app: &Application, portees: Value) -> (i64, String) {
    let reponse = app.post("/api/mcp-tokens").json(json!({ "name": "essai", "scopes": portees })).await;
    reponse.assert_status(201);
    let corps = reponse.json();
    (corps["id"].as_i64().unwrap(), corps["token"].as_str().unwrap().to_owned())
}

async fn demander(app: &Application, jeton: &str, methode: &str, params: Value) -> Value {
    let reponse = app
        .post("/mcp")
        .header("authorization", format!("Bearer {jeton}"))
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": methode, "params": params }))
        // Après `json`, qui pose le sien.
        .header("accept", "application/json, text/event-stream")
        .await;
    reponse.assert_ok();
    reponse.json().clone()
}

async fn outils(app: &Application, jeton: &str) -> Vec<Value> {
    demander(app, jeton, "tools/list", json!({})).await["result"]["tools"].as_array().unwrap().clone()
}

/// Ce que l'outil rend, ou la phrase de son refus.
async fn appeler(app: &Application, jeton: &str, outil: &str, arguments: Value) -> Result<Value, String> {
    let rendu = demander(app, jeton, "tools/call", json!({ "name": outil, "arguments": arguments })).await;
    let texte = rendu["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{outil} : {rendu}"));
    if rendu["result"]["isError"] == true { Err(texte.into()) } else { Ok(serde_json::from_str(texte).unwrap()) }
}

async fn en_file(app: &Application) -> usize {
    app.resolve::<Runtime>().await.vue().machines[0].file.total
}

#[laravel::test]
async fn sans_jeton_valide_rien_ne_repond(app: Application) {
    let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    app.post("/mcp").json(corps.clone()).await.assert_status(401);
    app.get("/mcp").await.assert_status(401);
    for refuse in ["Bearer inconnu", "Bearer ", "Basic abc"] {
        app.post("/mcp").header("authorization", refuse).json(corps.clone()).await.assert_status(401);
    }

    let (id, jeton) = creer(&app, json!(["statut:lecture"])).await;
    assert!(!outils(&app, &jeton).await.is_empty());
    app.delete(format!("/api/mcp-tokens/{id}")).await.assert_ok();
    let reponse = app.post("/mcp").header("authorization", format!("Bearer {jeton}")).json(corps).await;
    reponse.assert_status(401);
    app.delete(format!("/api/mcp-tokens/{id}")).await.assert_status(404);
    app.delete("/api/mcp-tokens/abc").await.assert_status(400);
}

#[laravel::test]
async fn un_autre_site_reste_dehors_meme_avec_un_jeton(app: Application) {
    let (_, jeton) = creer(&app, json!(["statut:lecture"])).await;
    for (entete, valeur) in [("origin", "http://pirate.example"), ("host", "pirate.example")] {
        app.post("/mcp")
            .header("authorization", format!("Bearer {jeton}"))
            .header(entete, valeur)
            .json(json!({}))
            .await
            .assert_forbidden();
    }
    app.post("/api/mcp-tokens").header("origin", "http://pirate.example").json(json!({})).await.assert_forbidden();
}

#[laravel::test]
async fn un_jeton_ne_se_montre_qu_une_fois(app: Application) {
    app.get("/mcp-tokens").await.assert_ok();
    let (id, jeton) = creer(&app, json!(["grains:lecture", "grains:action"])).await;
    let liste = app.get("/api/mcp-tokens").await;
    let corps = liste.json();
    assert_eq!((&corps["tokens"][0]["id"], &corps["tokens"][0]["lastUsedAt"]), (&json!(id), &Value::Null));
    assert_eq!(corps["tokens"][0]["scopes"], json!(["grains:lecture", "grains:action"]));
    assert_eq!(corps["naturesParCategorie"]["statut"], json!(["lecture"]));
    assert!(!liste.text().contains(&jeton));
    assert!(!app.get("/api/status").await.text().contains(&jeton));

    for refuse in [
        json!({}),
        json!({ "name": "  " }),
        json!({ "name": "x".repeat(61) }),
        json!({ "name": "a", "scopes": ["statut:action"] }),
        json!({ "name": "a", "scopes": ["machines:lecture"] }),
    ] {
        app.post("/api/mcp-tokens").json(refuse).await.assert_status(400);
    }
}

#[laravel::test(app = commandes_permises)]
async fn un_outil_hors_de_portee_n_existe_pas(app: Application) {
    app.resolve::<Runtime>().await.demarrer().await.unwrap();
    let (_, vide) = creer(&app, json!([])).await;
    assert!(outils(&app, &vide).await.is_empty());

    let (_, jeton) = creer(&app, json!(["boissons:lecture", "statut:lecture"])).await;
    let connus = outils(&app, &jeton).await;
    let noms: Vec<_> = connus.iter().map(|o| o["name"].as_str().unwrap()).collect();
    assert_eq!(
        noms,
        ["get_status", "list_machines", "get_machine", "get_system", "get_stats", "list_beverages", "get_beverage"]
    );
    assert!(connus.iter().all(|o| o["annotations"]["readOnlyHint"] == true));

    let preparer = json!({ "name": "start_beverage", "arguments": { "beverageId": 1, "profileId": 1 } });
    let refus = demander(&app, &jeton, "tools/call", preparer).await;
    assert!(refus["error"]["message"].as_str().unwrap().contains("hors de la portée"), "{refus}");
    assert_eq!(en_file(&app).await, 0);
    // Le journal a sa propre portée : l'état ne le laisse pas passer.
    let statut = appeler(&app, &jeton, "get_status", json!({})).await.unwrap();
    assert_eq!((&statut["machine"]["id"], &statut["machine"]["journal"]), (&json!("m1"), &Value::Null));
}

#[laravel::test(app = commandes_permises)]
async fn la_lecture_ne_declenche_rien(app: Application) {
    app.resolve::<Runtime>().await.demarrer().await.unwrap();
    let categories = ["statut", "journal", "boissons", "profils", "grains", "recettes", "reglages"];
    let (_, jeton) = creer(&app, json!(categories.map(|c| format!("{c}:lecture")))).await;
    for outil in outils(&app, &jeton).await {
        let nom = outil["name"].as_str().unwrap();
        let arguments = match nom {
            "get_beverage" => json!({ "beverageId": 1 }),
            "bean_adapt_simulate" => {
                json!({ "grinder": 4, "temperature": 1, "aroma": 3, "flowTime": 20, "crema": 2, "taste": 2 })
            }
            "bean_adapt_creation_rule" => json!({ "melange": 1, "torrefaction": 2 }),
            _ => json!({}),
        };
        appeler(&app, &jeton, nom, arguments).await.unwrap_or_else(|refus| panic!("{nom} : {refus}"));
    }
    let vue = app.resolve::<Runtime>().await.vue();
    assert_eq!((vue.machines[0].file.total, vue.machines[0].ecoute_jusqua), (0, None));
}

#[laravel::test(app = commandes_permises)]
async fn une_preparation_part_une_fois_et_comme_par_l_api(app: Application) {
    app.resolve::<Runtime>().await.demarrer().await.unwrap();
    let (_, jeton) = creer(&app, json!(["boissons:action"])).await;
    for (arguments, motif) in [
        (json!({}), "attendus"),
        (json!({ "beverageId": 1 }), "attendus"),
        (json!({ "beverageId": 99, "profileId": 1 }), "inconnue"),
        (json!({ "beverageId": 1, "profileId": 1, "machin": "m1" }), "machin"),
        (json!({ "beverageId": 1, "profileId": 1, "machine": "m9" }), "m9"),
        (json!({ "beverageId": "1", "profileId": 1 }), "arguments refusés"),
        (json!({ "beverageId": 1, "profileId": 1, "params": [{ "id": 1, "value": 70_000 }] }), "arguments refusés"),
        (json!({ "recipeId": "absente" }), "recette inconnue"),
    ] {
        let refus = appeler(&app, &jeton, "start_beverage", arguments.clone()).await.unwrap_err();
        assert!(refus.contains(motif), "{arguments} : {refus}");
    }
    assert_eq!(en_file(&app).await, 0);

    let par_mcp = appeler(&app, &jeton, "start_beverage", json!({ "beverageId": 1, "profileId": 1 })).await.unwrap();
    assert_eq!(en_file(&app).await, 1);
    let corps = json!({ "action": "dispense", "beverageId": 1, "profileId": 1 });
    // Un second écran, ou l'assistant qui insiste : un seul café.
    let refus = app.post("/api/command").json(corps.clone()).await;
    refus.assert_status(409);
    assert!(refus.json()["error"].as_str().unwrap().contains("déjà en cours"));
    // Rien n'est parti : aucun profil n'a été imposé à la machine.
    assert_eq!(app.get("/api/profiles").await.json()["active"], Value::Null);

    let arret = appeler(&app, &jeton, "stop_beverage", json!({})).await.unwrap();
    assert_eq!(arret["program"], "Arrêt");
    assert_eq!(en_file(&app).await, 1, "la boisson pas encore partie est annulée, l'arrêt part quand même");
    let par_l_api = app.post("/api/command").json(corps).await.json().clone();
    assert!(!par_mcp["frameHex"].as_str().unwrap().is_empty());
    assert_eq!(par_mcp["frameHex"], par_l_api["frameHex"]);
}

#[laravel::test(app = en_lecture_seule)]
async fn le_verrou_vaut_aussi_pour_les_outils(app: Application) {
    app.resolve::<Runtime>().await.demarrer().await.unwrap();
    let (_, jeton) = creer(&app, json!(["boissons:action", "grains:action"])).await;
    let grain = json!({ "index": 1, "name": "Moka", "grinder": 4, "temperature": 1, "aroma": 3 });
    for (outil, arguments) in [
        ("start_beverage", json!({ "beverageId": 1, "profileId": 1 })),
        ("stop_beverage", json!({})),
        ("bean_adapt_save", grain),
    ] {
        let refus = appeler(&app, &jeton, outil, arguments).await.unwrap_err();
        assert!(refus.contains("COFFEELINK_COMMANDES"), "{outil} : {refus}");
    }
    assert_eq!(en_file(&app).await, 0);
}

#[laravel::test(app = commandes_permises)]
async fn les_outils_ecrivent_dans_la_machine_une_fois_son_modele_connu(app: Application) {
    app.resolve::<Runtime>().await.demarrer().await.unwrap();
    let (_, jeton) = creer(&app, json!(["profils:action", "reglages:action"])).await;
    let ecritures = [
        ("rename_profile", json!({ "profileId": 2, "name": "Alix", "icon": 3 }), "0d 1c a5 f0 02 02 00 41"),
        ("set_favorite_profile", json!({ "profileId": 2, "beverageIds": [7, 1] }), "0d 12 ad f0 02 07 01 00"),
        ("write_settings", json!({ "cle": "autoOff", "value": 3 }), "0d 0b 90 0f 00 3e 00 00 00 03"),
    ];
    for (outil, arguments, _) in &ecritures {
        let refus = appeler(&app, &jeton, outil, arguments.clone()).await.unwrap_err();
        assert!(refus.contains("modèle"), "{outil} : {refus}");
    }
    assert_eq!(en_file(&app).await, 0);

    app.resolve::<Base>().await.machine("m1").definir_meta("model", &json!({ "key": "17055" }), 1).unwrap();
    for (outil, arguments, octets) in ecritures {
        let rendu = appeler(&app, &jeton, outil, arguments).await.unwrap_or_else(|r| panic!("{outil} : {r}"));
        assert!(rendu["frameHex"].as_str().unwrap().starts_with(octets), "{outil} : {rendu}");
    }
}

#[laravel::test]
async fn vider_le_journal_demande_sa_portee(app: Application) {
    let (_, lecteur) = creer(&app, json!(["journal:lecture"])).await;
    let vider = json!({ "name": "clear_journal", "arguments": { "source": "machine" } });
    let refus = demander(&app, &lecteur, "tools/call", vider).await;
    assert!(refus["error"]["message"].as_str().unwrap().contains("hors de la portée"), "{refus}");

    let (_, jeton) = creer(&app, json!(["journal:action"])).await;
    appeler(&app, &jeton, "clear_journal", json!({ "source": "autre" })).await.unwrap_err();
    let rendu = appeler(&app, &jeton, "clear_journal", json!({ "source": "machine" })).await.unwrap();
    assert_eq!((&rendu["source"], rendu["efface"].as_u64() > Some(0)), (&json!("machine"), true));
}

#[laravel::test]
async fn une_configuration_se_change_en_partie(app: Application) {
    let (_, jeton) = creer(&app, json!(["grains:action", "grains:lecture"])).await;
    let neuve = json!({ "name": "Moka", "grinder": 4, "temperature": 1, "aroma": 3, "roast": 2 });
    let creee = appeler(&app, &jeton, "create_bean_preset", neuve).await.unwrap();
    let id = creee["preset"]["id"].clone();
    let changee =
        appeler(&app, &jeton, "update_bean_preset", json!({ "id": id, "grinder": 5 })).await.unwrap()["preset"].clone();
    assert_eq!(
        (&changee["name"], &changee["grinder"], &changee["aroma"], &changee["roast"]),
        (&json!("Moka"), &json!(5), &json!(3), &json!(2))
    );
    let refus = appeler(&app, &jeton, "update_bean_preset", json!({ "id": "b99", "grinder": 5 })).await.unwrap_err();
    assert!(refus.contains("inconnue"), "{refus}");
    appeler(&app, &jeton, "update_bean_preset", json!({ "id": id, "grinder": 99 })).await.unwrap_err();
    let rendu = appeler(&app, &jeton, "delete_bean_preset", json!({ "id": id })).await.unwrap();
    assert_eq!((&rendu["removed"], &rendu["presets"]), (&json!(true), &json!([])));
}

#[laravel::test]
async fn le_journal_se_lit_par_la_suite(app: Application) {
    let (_, jeton) = creer(&app, json!(["journal:lecture"])).await;
    let tout = appeler(&app, &jeton, "get_journal", json!({})).await.unwrap();
    assert_eq!((&tout["complet"], &tout["lignes"][0]["sujet"]), (&json!(true), &json!("jeton MCP")));
    creer(&app, json!([])).await;
    let suite = appeler(&app, &jeton, "get_journal", json!({ "depuis": tout["jusqu"] })).await.unwrap();
    assert_eq!((&suite["complet"], suite["lignes"].as_array().unwrap().len()), (&json!(false), 1));
    let perdu = appeler(&app, &jeton, "get_journal", json!({ "depuis": 9_999_999 })).await.unwrap();
    assert_eq!(perdu["complet"], true);
}

#[laravel::test]
async fn un_usage_qui_ne_se_note_pas_n_empeche_pas_l_acces() {
    let dossier = tempfile::tempdir().unwrap();
    let chemin = dossier.path().join("lan-server.db").to_str().unwrap().to_owned();
    let app = app::testing::configure().with_env("DATABASE_FILE", chemin.clone()).create();
    let (_, jeton) = creer(&app, json!(["statut:lecture"])).await;
    let panne = "CREATE TRIGGER panne BEFORE UPDATE ON mcp_tokens BEGIN SELECT RAISE(ABORT, 'panne'); END";
    SqliteConnection::establish(&chemin).unwrap().batch_execute(panne).unwrap();
    assert!(!outils(&app, &jeton).await.is_empty());
    assert_eq!(app.resolve::<Base>().await.jetons().unwrap()[0].utilise, None);
}
