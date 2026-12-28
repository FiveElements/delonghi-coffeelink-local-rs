//! Les profils de grains, comparés au TypeScript d'origine (`scripts/generer-fixtures.mjs`).
#![allow(clippy::unwrap_used)]

use coffeelink_core::grains::{self, Emplacement, Reglages};
use coffeelink_core::{ecam, photo};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reference {
    bornes: Value,
    lectures: Vec<(u8, String)>,
    selections: Vec<(i64, String)>,
    ecritures: Vec<Ecriture>,
    profils: Vec<Cas>,
    synchros: Vec<Cas>,
    affinages: Vec<Affinage>,
    compositions: Vec<Composition>,
    photos: Vec<PhotoRef>,
}

#[derive(Deserialize)]
struct Ecriture {
    index: i64,
    nom: String,
    reglages: [i64; 3],
    visible: bool,
    trame: String,
}

/// `attendu` vide : le TypeScript a refusé.
#[derive(Deserialize)]
struct Cas {
    valeur: String,
    attendu: Option<Value>,
}

#[derive(Deserialize)]
struct Affinage {
    actuels: [i64; 3],
    ecoulement: f64,
    crema: i64,
    gout: i64,
    attendu: Option<Value>,
}

#[derive(Deserialize)]
struct Composition {
    melange: i64,
    torrefaction: i64,
    attendu: Option<Value>,
}

#[derive(Deserialize)]
struct PhotoRef {
    url: String,
    /// Octets nuls à ajouter : une image trop lourde n'a pas sa place dans une fixture.
    #[serde(default)]
    remplissage: usize,
    mime: Option<String>,
    taille: Option<usize>,
    /// Le type que montrent les octets.
    contenu: Option<String>,
    erreur: Option<String>,
}

fn reference() -> Reference {
    serde_json::from_str(include_str!("../../../fixtures/grains.json")).unwrap()
}

#[test]
fn les_trames_sont_celles_de_typescript() {
    let r = reference();
    assert_eq!(r.bornes, json!([grains::MOUTURE, grains::TEMPERATURE, grains::AROME]));
    assert_eq!(r.lectures.len(), 10);
    for (index, trame) in r.lectures {
        assert_eq!(ecam::hexa(&grains::demande(index)), trame);
    }
    for (index, trame) in r.selections {
        assert_eq!(ecam::hexa(&grains::selection(Emplacement::new(index).unwrap())), trame);
    }
    assert!(r.ecritures.len() > 200);
    for e in r.ecritures {
        let [mouture, temperature, arome] = e.reglages;
        let reglages = Reglages::new(mouture, temperature, arome).unwrap();
        let trame = grains::ecriture(Emplacement::new(e.index).unwrap(), &e.nom, reglages, e.visible);
        assert_eq!(ecam::hexa(&trame), e.trame, "{}", e.nom);
    }
}

#[test]
fn rien_hors_bornes_ne_s_encode() {
    for index in [i64::MIN, -1, 0, 6, 256, 257, i64::MAX] {
        assert!(Emplacement::new(index).is_err(), "{index}");
    }
    for [m, t, a] in [[0, 3, 3], [8, 3, 3], [4, -1, 3], [4, 6, 3], [4, 3, 0], [4, 3, 6], [257, 3, 3], [4, 256, 3]] {
        assert!(Reglages::new(m, t, a).is_err(), "{m} {t} {a}");
    }
    assert!(Reglages::new(1, 0, 1).is_ok() && Reglages::new(7, 5, 5).is_ok());
}

#[test]
fn les_reponses_se_lisent_comme_en_typescript() {
    let r = reference();
    for c in &r.profils {
        let obtenu = grains::decoder(&c.valeur).ok().map(|p| serde_json::to_value(p).unwrap());
        assert_eq!(obtenu, c.attendu, "{}", c.valeur);
    }
    for c in &r.synchros {
        let obtenu = grains::decoder_synchro(&c.valeur).ok().map(|s| serde_json::to_value(s).unwrap());
        assert_eq!(obtenu, c.attendu, "{}", c.valeur);
    }
    for cas in [&r.profils, &r.synchros] {
        assert!(cas.iter().any(|c| c.attendu.is_none()) && cas.iter().any(|c| c.attendu.is_some()));
    }
}

#[test]
fn l_affinage_suit_la_meme_regle() {
    let r = reference();
    assert!(r.affinages.len() > 500);
    for a in r.affinages {
        let obtenu = grains::affiner(a.actuels, a.ecoulement, a.crema, a.gout).ok();
        let quoi = format!("{:?} {} {} {}", a.actuels, a.ecoulement, a.crema, a.gout);
        assert_eq!(obtenu.map(|o| serde_json::to_value(o).unwrap()), a.attendu, "{quoi}");
    }
    for ecoulement in [f64::NAN, -0.1, 120.5, f64::INFINITY] {
        assert!(grains::affiner([4, 3, 3], ecoulement, 2, 2).is_err());
    }
    for c in r.compositions {
        let obtenu = grains::composer(c.melange, c.torrefaction).ok();
        assert_eq!(obtenu.map(|o| serde_json::to_value(o).unwrap()), c.attendu, "{} {}", c.melange, c.torrefaction);
    }
}

#[test]
fn les_photos_passent_les_memes_controles() {
    for p in reference().photos {
        // Trois octets nuls font quatre « A ».
        let url = p.url + &"A".repeat(p.remplissage / 3 * 4);
        let debut: String = url.chars().take(60).collect();
        match (photo::decoder(&url), p.erreur) {
            (Ok(photo), None) => {
                assert_eq!((Some(photo.mime), Some(photo.octets.len())), (p.mime.as_deref(), p.taille), "{debut}");
            }
            (Err(refus), Some(erreur)) => assert_eq!(refus.to_string(), erreur, "{debut}"),
            // Plus strict que l'origine, qui croit le type annoncé.
            (Err(photo::Refus::Contenu(_)), None) => assert_ne!(p.contenu, p.mime, "{debut}"),
            (obtenu, attendu) => panic!("{debut} : {obtenu:?} au lieu de {attendu:?}"),
        }
    }
}
