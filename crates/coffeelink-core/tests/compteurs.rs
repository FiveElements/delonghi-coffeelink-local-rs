//! Les compteurs nommés et les sommes de contrôle, comparés au TypeScript d'origine.

#![allow(clippy::unwrap_used)]

use coffeelink_core::compteurs::{COMPTEURS, CONNUS, Sujet, convertir, lire, portee, sens_du_mot};
use coffeelink_core::{catalogue, sommes};
use serde_json::{Map, Value, json};

fn reference() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/compteurs.json")).unwrap()
}

fn liste(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}

#[test]
fn la_table_des_noms_est_la_meme() {
    let r = reference();
    let obtenus: Vec<_> = COMPTEURS
        .iter()
        .map(|c| {
            let (cle, boisson) = match c.sujet {
                Sujet::Cle(cle) => (Some(cle), None),
                Sujet::Boisson(id) => (None, Some(id)),
            };
            let connue = boisson.and_then(catalogue::libelle);
            json!([c.propriete, {
                "cle": cle, "boisson": boisson, "source": c.source, "famille": c.famille, "diviseur": c.diviseur,
                "unite": c.unite, "libelle": connue.map(|b| b.0), "slug": connue.map(|b| b.1),
            }])
        })
        .collect();
    assert_eq!(Value::from(obtenus), r["compteurs"]);
    for nom in ["app", "tous"] {
        assert_eq!(json!(portee(nom).unwrap()), r["portees"][nom], "{nom}");
    }
    assert!(portee("autre").is_none());
    let connus: Vec<_> = CONNUS.iter().map(|c| json!([c.id, c.cle, c.diviseur])).collect();
    assert_eq!(Value::from(connus), r["connus"]);
    let mots = (0..=u16::MAX).filter_map(|id| sens_du_mot(id).map(|(cle, unite)| json!([id, cle, unite])));
    assert_eq!(Value::from(mots.collect::<Vec<_>>()), r["mots"]);
}

#[test]
fn les_valeurs_se_lisent_comme_en_typescript() {
    let r = reference();
    for cas in liste(&r["lectures"]) {
        let obtenu = lire(cas[0].as_str().unwrap());
        assert_eq!(obtenu.as_ref().map(|l| l.valeur), cas[1]["value"].as_i64(), "{}", cas[0]);
        let detail = obtenu.and_then(|l| l.detail).map_or(Value::Null, Value::Object);
        assert_eq!(detail.to_string().replace("2.0", "2"), cas[1]["breakdown"].to_string(), "{}", cas[0]);
    }
    for cas in liste(&r["conversions"]) {
        let brut = cas[0].as_i64().unwrap();
        assert_eq!(Some(convertir(brut, Some(2000))), cas[1].as_f64(), "{brut}");
        assert_eq!(Some(convertir(brut, None)), cas[2].as_f64(), "{brut}");
    }
}

/// Plus prudent que l'origine, qui compte ces valeurs pour zéro ou perd leurs derniers chiffres.
#[test]
fn ce_qui_n_est_pas_un_nombre_ne_vaut_pas_zero() {
    for valeur in [r#"{"a":null}"#, r#"{"a":""}"#, r#"{"a":[]}"#, "9007199254740993", "99999999999999999999", ""] {
        assert_eq!(lire(valeur), None, "{valeur}");
    }
}

#[test]
fn les_sommes_de_controle_se_lisent_comme_en_typescript() {
    let r = &reference()["sommes"];
    let demande: String = sommes::demande().iter().map(|o| format!("{o:02x}")).collect();
    assert_eq!(r["demande"], demande);
    let cas = liste(&r["trames"]);
    assert!(cas.iter().any(|c| c["attendu"].is_null()) && cas.iter().any(|c| !c["attendu"].is_null()));
    for c in cas {
        let obtenu = sommes::decoder(c["valeur"].as_str().unwrap()).ok();
        assert_eq!(serde_json::to_value(obtenu).unwrap(), c["attendu"], "{}", c["valeur"]);
    }
}

#[test]
fn les_changements_se_deduisent_comme_en_typescript() {
    let r = &reference()["sommes"];
    fn objet(v: &Value) -> Option<&Map<String, Value>> {
        v.as_object()
    }
    for c in liste(&r["paires"]) {
        let (avant, apres) = (objet(&c["avant"]), objet(&c["apres"]));
        assert_eq!(json!(sommes::differences(avant, apres)), c["changes"], "{c}");
        assert_eq!(sommes::perimees(avant, apres), c["perimees"], "{c}");
    }
}
