//! Les écritures dans les profils et les réglages, comparées octet par octet au TypeScript.
#![allow(clippy::unwrap_used)]

use coffeelink_core::boisson::{self, Reglage};
use coffeelink_core::ecam::{Generation, MODES_MONITOR, demande_mode};
use coffeelink_core::profils::{Famille, favoris, nommer};
use coffeelink_core::reglages::{self, REGLAGES, Refus};
use coffeelink_core::transfert::planifier;
use serde_json::{Value, json};

fn profils() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/profils.json")).unwrap()
}

fn reference() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/reglages.json")).unwrap()
}

fn hexa(trame: &[u8]) -> String {
    trame.iter().map(|o| format!("{o:02x}")).collect()
}

fn nombre<T: TryFrom<u64, Error: std::fmt::Debug>>(v: &Value) -> T {
    v.as_u64().unwrap().try_into().unwrap()
}

fn liste(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}

fn couples(v: &Value) -> Vec<Reglage> {
    serde_json::from_value(v.clone()).unwrap()
}

/// Les numéros valides dépendent du modèle : c'est l'application qui les contrôle.
#[test]
fn les_noms_s_ecrivent_comme_typescript() {
    let mut refuses = 0;
    for c in liste(&profils()["noms"]) {
        let (famille, max) = if c["kind"] == "profile" { (Famille::Profils, 5) } else { (Famille::Recettes, 6) };
        let numero: u8 = nombre(&c["index"]);
        if !(1..=max).contains(&numero) {
            assert_eq!(c["trame"], Value::Null);
            continue;
        }
        let trame = nommer(famille, numero, c["name"].as_str().unwrap(), nombre(&c["icon"]));
        refuses += usize::from(trame.is_err());
        assert_eq!(json!(trame.map(|t| hexa(&t)).ok()), c["trame"], "{c}");
        if c["trame"].is_string() {
            assert_eq!(famille.propriete(numero), c["relue"], "{c}");
        }
    }
    assert!(refuses > 10, "les noms trop longs doivent être couverts");
    // La version Node.js laissait le serveur effacer un nom ; seule sa page l'empêchait.
    nommer(Famille::Profils, 1, "  ", 0).unwrap_err();
}

#[test]
fn les_favoris_s_ecrivent_comme_typescript() {
    for c in liste(&profils()["favoris"]) {
        let ordre: Vec<u8> = liste(&c["beverageIds"]).iter().map(nombre).collect();
        let profil: u8 = nombre(&c["profileId"]);
        // Profil et boissons inconnus sont refusés par l'application, qui a le catalogue.
        if (1..=5).contains(&profil) && !ordre.contains(&99) {
            assert_eq!(json!(favoris(profil, &ordre).map(|t| hexa(&t)).ok()), c["trame"], "{c}");
        }
    }
}

#[test]
fn une_recette_s_enregistre_comme_typescript() {
    let mut refuses = 0;
    for c in liste(&profils()["enregistrements"]) {
        let trame = boisson::enregistrer(nombre(&c["boisson"]), nombre(&c["profil"]), &couples(&c["reglages"]));
        refuses += usize::from(trame.is_err());
        assert_eq!(json!(trame.map(|t| hexa(&t)).ok()), c["trame"], "{c}");
    }
    assert!(refuses > 5);
}

#[test]
fn un_transfert_se_planifie_comme_typescript() {
    for c in liste(&profils()["transferts"]) {
        let cible: Vec<u8> = liste(&c["cible"]).iter().map(nombre).collect();
        let attendu = &c["attendu"];
        match planifier(&couples(&c["params"]), &cible) {
            Ok(plan) => assert_eq!(
                json!({ "params": plan.reglages, "retires": plan.retires, "absents": plan.absents, "raison": null }),
                *attendu,
                "{c}"
            ),
            Err(refus) => assert_eq!(refus.cle(), attendu["raison"], "{c}"),
        }
    }
}

#[test]
fn une_option_manquante_ne_passe_pas_inapercue() {
    let perso = [1, 2, 4, 9, 12, 24, 25, 28];
    let manquantes = |recette: &[(u8, u16)]| {
        let recette: Vec<_> = recette.iter().map(|&(id, value)| Reglage { id, value }).collect();
        planifier(&recette, &perso).unwrap().options_manquantes()
    };
    assert_eq!(manquantes(&[(1, 40), (2, 3), (4, 0)]), [0; 0], "sans lait, ses options sont sans objet");
    assert_eq!(manquantes(&[(1, 40), (2, 3), (4, 0), (9, 100), (28, 2)]), [12], "un cappuccino n'a pas d'ordre");
    assert_eq!(manquantes(&[(1, 40)]), [2, 4]);
}

#[test]
fn les_demandes_d_etat_sont_celles_de_typescript() {
    let modes: Vec<_> = MODES_MONITOR.iter().map(|&m| hexa(&demande_mode(m))).collect();
    assert_eq!(json!(modes), profils()["modes"]);
}

#[test]
fn la_table_des_reglages_est_celle_de_typescript() {
    let table: Vec<_> = REGLAGES
        .iter()
        .map(|r| {
            let proprietes = r
                .propriete(Generation::Classic)
                .map(|classique| json!({ "classic": classique, "striker": r.propriete(Generation::Striker) }));
            let bits: Vec<_> = r.bits.iter().map(|b| json!([b.cle, b.bit, b.inverse, b.drapeau])).collect();
            json!({
                "addr": r.adresse, "cle": r.cle, "supporte": r.drapeau, "min": r.min, "max": r.max,
                "proprietes": proprietes, "bits": bits,
            })
        })
        .collect();
    assert_eq!(json!(table), reference()["table"]);
}

#[test]
fn les_trames_de_reglage_sont_celles_de_typescript() {
    let r = reference();
    for c in liste(&r["lectures"]) {
        assert_eq!(hexa(&reglages::demande(nombre(&c[0]), nombre(&c[1]))), c[2]);
    }
    for c in liste(&r["ecritures"]) {
        assert_eq!(hexa(&reglages::ecriture(nombre(&c[0]), nombre(&c[1]))), c[2]);
    }
    let mut refuses = 0;
    for c in liste(&r["reponses"]) {
        let releve = reglages::decoder(c["valeur"].as_str().unwrap());
        refuses += usize::from(releve.is_err());
        assert_eq!(json!(releve.ok()), c["attendu"], "{c}");
    }
    assert!(refuses >= 6);
}

#[test]
fn un_ordre_est_accepte_ou_refuse_comme_par_typescript() {
    let r = reference();
    for c in liste(&r["ordres"]) {
        let corps = &c["corps"];
        let ordre = reglages::preparer(
            corps["cle"].as_str().unwrap(),
            corps["value"].as_i64(),
            corps["on"].as_bool(),
            |_| c["modele"] == "tous",
            |adresse| c["lue"].as_u64().filter(|_| adresse == 63).map(|v| v.try_into().unwrap()),
        );
        let obtenu = ordre.map(|o| json!({ "addr": o.adresse(), "value": o.valeur(), "trame": hexa(&o.trame()) })).ok();
        assert_eq!(json!(obtenu), c["attendu"], "{c}");
    }
}

/// Là où la version Node.js devinait.
#[test]
fn un_ordre_incomplet_ou_trop_large_est_refuse() {
    let preparer = |cle, valeur, actif, lue| reglages::preparer(cle, valeur, actif, |_| true, |_| lue).unwrap_err();
    assert!(matches!(preparer("buzzer", None, None, Some(4)), Refus::Forme(..)), "ni activé ni désactivé");
    assert!(matches!(preparer("temperature", None, Some(true), None), Refus::Forme(..)));
    assert!(matches!(preparer("userConf", Some(0), None, Some(4)), Refus::Forme(..)), "tous les bits d'un coup");
    assert!(matches!(preparer("buzzer", None, Some(true), Some(0x100)), Refus::NonLu(_)), "octets inconnus perdus");
}

/// La machine renvoie nos propres demandes : leur écho n'est pas une réponse.
#[test]
fn l_echo_d_une_demande_n_est_pas_une_reponse() {
    let valeur = |trame: &[u8]| coffeelink_core::ecam::valeur_datapoint(trame, 0);
    assert!(!reglages::est_reponse(&valeur(&reglages::demande(64, 2))));
    assert!(reglages::est_reponse(reference()["reponses"][1]["valeur"].as_str().unwrap()));
    assert!(!reglages::est_reponse(""));
}
