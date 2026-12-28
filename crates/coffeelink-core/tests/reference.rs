//! Le portage, comparé aux vecteurs produits par le code TypeScript d'origine
//! (`scripts/generer-fixtures.mjs`).
#![allow(clippy::unwrap_used)]

use coffeelink_core::ecam::{self, TrameInvalide};
use coffeelink_core::monitor;
use coffeelink_core::session::{Echange, Enveloppe, Refus, Role, SessionLan};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct EchangeRef {
    cle_lan: String,
    random1: String,
    random2: String,
    time1: String,
    time2: String,
}

#[derive(Deserialize)]
struct Message {
    data: String,
    corps: String,
}

#[derive(Deserialize)]
struct SessionRef {
    echange: EchangeRef,
    client: Vec<Message>,
    device: Vec<Message>,
}

#[derive(Deserialize)]
struct MonitorRef {
    valeur: String,
    attendu: Value,
}

fn reference() -> SessionRef {
    serde_json::from_str(include_str!("../../../fixtures/session.json")).unwrap()
}

fn session(r: &EchangeRef, role: Role) -> SessionLan {
    SessionLan::new(
        &Echange {
            cle_lan: r.cle_lan.as_bytes(),
            random1: &r.random1,
            random2: &r.random2,
            time1: &r.time1,
            time2: &r.time2,
        },
        role,
    )
}

fn enveloppe(corps: &str) -> Enveloppe {
    serde_json::from_str(corps).unwrap()
}

#[test]
fn chiffre_a_l_octet_pres_comme_typescript() {
    let r = reference();
    for (role, messages) in [(Role::Client, &r.client), (Role::Device, &r.device)] {
        let mut s = session(&r.echange, role);
        for m in messages {
            assert_eq!(s.encapsuler(&m.data), m.corps, "{role:?} {}", m.data);
        }
    }
}

#[test]
fn dechiffre_les_messages_de_typescript() {
    let r = reference();
    for (role, messages) in [(Role::Client, &r.device), (Role::Device, &r.client)] {
        let mut s = session(&r.echange, role);
        for (i, m) in messages.iter().enumerate() {
            let attendu = format!(r#"{{"seq_no":{i},"data":{}}}"#, m.data);
            assert_eq!(s.decapsuler(&enveloppe(&m.corps)).unwrap(), attendu);
        }
    }
}

#[test]
fn une_signature_fausse_est_refusee_sans_decaler_le_flux() {
    let r = reference();
    let mut s = session(&r.echange, Role::Client);
    let mut faux = enveloppe(&r.device[0].corps);
    faux.sign = enveloppe(&r.device[1].corps).sign;
    assert_eq!(s.decapsuler(&faux), Err(Refus::SignatureInvalide));
    assert!(s.decapsuler(&enveloppe(&r.device[1].corps)).is_ok());

    let mut sans = enveloppe(&r.device[2].corps);
    sans.sign = None;
    assert_eq!(s.decapsuler(&sans), Err(Refus::SignatureAbsente));
}

#[test]
fn une_charge_incomplete_ne_consomme_rien() {
    let r = reference();
    let mut s = session(&r.echange, Role::Client);
    let coupe = Enveloppe { enc: "AAAA".into(), sign: None };
    assert_eq!(s.decapsuler(&coupe), Err(Refus::Taille(3)));
    assert!(s.decapsuler(&enveloppe(&r.device[0].corps)).is_ok());
}

/// Un rejeu ne passe la signature que si le bloc précédent est celui de l'original : sinon CBC
/// brouille son début. On rejoue donc un message d'un seul bloc suivi de lui-même.
#[test]
fn un_rejeu_n_est_jamais_accepte() {
    let r = reference();
    let mut s = session(&r.echange, Role::Client);
    let premier = enveloppe(&r.device[0].corps);
    assert!(s.decapsuler(&premier).is_ok());
    assert!(s.decapsuler(&premier).is_err());
}

#[test]
fn decode_le_monitor_comme_typescript() {
    let cas: Vec<MonitorRef> = serde_json::from_str(include_str!("../../../fixtures/monitor.json")).unwrap();
    assert!(cas.len() > 50);
    for c in cas {
        let obtenu = serde_json::to_value(monitor::decoder(&c.valeur).unwrap()).unwrap();
        assert_eq!(obtenu, c.attendu);
    }
}

#[test]
fn refuse_une_trame_abimee() {
    let mut trame = vec![0xd0, 0x12, 0x75, 0x0f, 2, 0, 1, 8, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0xce, 0x67];
    assert!(ecam::trame_entiere(&trame).is_ok());
    assert!(matches!(ecam::trame_entiere(&trame[..9]), Err(TrameInvalide::Tronquee { .. })));
    trame[8] = 1;
    assert!(matches!(ecam::trame_entiere(&trame), Err(TrameInvalide::Corrompue { .. })));
    for n in 0..=255 {
        let _ = ecam::trame_entiere(&[0xd0, n, 0, 0]);
        let _ = ecam::trame_entiere(&[n]);
    }
}

#[test]
fn la_demande_de_monitor_est_bien_formee() {
    let trame = ecam::demande_monitor();
    assert_eq!(trame[..4], [0x0d, 0x05, 0x75, 0x0f]);
    assert_eq!(ecam::trame_entiere(&trame).unwrap(), trame);
}
