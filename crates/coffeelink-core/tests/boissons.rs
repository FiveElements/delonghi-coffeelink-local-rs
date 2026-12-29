//! Les boissons, comparées octet par octet au TypeScript (`scripts/generer-fixtures.mjs`).
#![allow(clippy::unwrap_used)]

use coffeelink_core::boisson::{self, Action, Mode, Refus, Reglage};
use coffeelink_core::catalogue::{catalogue, fiche, generation, info};
use coffeelink_core::ecam::{Generation, trame_entiere};
use coffeelink_core::recettes::{self, Borne};
use serde_json::{Value, json};

fn reference() -> Value {
    serde_json::from_str(include_str!("../../../fixtures/boissons.json")).unwrap()
}

fn hexa(trame: &[u8]) -> String {
    trame.iter().map(|o| format!("{o:02x}")).collect()
}

fn octet(v: &Value) -> u8 {
    v.as_u64().unwrap().try_into().unwrap()
}

#[test]
fn les_catalogues_sont_ceux_de_typescript() {
    let r = reference();
    for (cle, m) in r["modeles"].as_object().unwrap() {
        let c = catalogue(Some(cle));
        assert_eq!(json!([c.cle, c.repli, c.modele.n_profiles]), json!([m["cle"], m["repli"], m["profils"]]), "{cle}");
        assert_eq!(generation(cle) == Generation::Striker, m["striker"] == true, "{cle}");
        let ids: Vec<_> = c.boissons.iter().map(|b| b.id.to_string()).collect();
        assert_eq!(ids.join(" "), m["ids"].as_str().unwrap(), "{cle}");
        let ingredients: Vec<_> =
            c.boissons.iter().map(|b| b.ingredients.iter().map(u8::to_string).collect::<Vec<_>>().join(",")).collect();
        assert_eq!(ingredients.join(" "), m["ingredients"].as_str().unwrap(), "{cle}");
        for b in &c.boissons {
            let obtenue = json!([
                b.label,
                b.slug,
                b.category,
                b.unaddressable,
                b.propriete_bornes(),
                b.propriete_valeurs(1),
                b.propriete_valeurs(2),
                b.propriete_valeurs(5),
            ]);
            assert_eq!(obtenue, r["boissons"][b.id.to_string()], "{cle} {}", b.id);
        }
    }
    assert!(catalogue(None).repli);
    assert_eq!(fiche("17055").unwrap()["appModelId"], "PD_SOUL");
    for (id, attendu) in (0..).zip(r["parametres"].as_array().unwrap()) {
        let i = info(id);
        assert_eq!(json!([i.name, i.label, i.unit, i.kind]), *attendu, "paramètre {id}");
    }
}

#[test]
fn les_trames_qui_agissent_sont_celles_de_typescript() {
    let r = reference();
    let mut refusees = 0;
    for c in r["preparations"].as_array().unwrap() {
        let reglages: Vec<Reglage> = serde_json::from_value(c["reglages"].clone()).unwrap();
        let action = Action::pour(&reglages);
        let trame = boisson::trame(octet(&c["boisson"]), octet(&c["profil"]), Mode::Preparer, action, &reglages);
        refusees += usize::from(trame.is_err());
        assert_eq!(json!(trame.ok().map(|t| hexa(&t))), c["trame"], "{c}");
    }
    assert!(refusees > 5, "les refus doivent être couverts");
    for c in r["arrets"].as_array().unwrap() {
        let trame = boisson::arreter(octet(&c["boisson"]), octet(&c["profil"]));
        assert_eq!(json!(trame.ok().map(|t| hexa(&t))), c["trame"], "{c}");
    }
    assert_eq!(hexa(&boisson::allumer()), r["allumer"]);
    assert_eq!(hexa(&boisson::eteindre()), r["eteindre"]);
    for p in r["profils"].as_array().unwrap() {
        assert_eq!(hexa(&boisson::choisir_profil(octet(&p[0]))), p[1]);
    }
    // La longueur tient sur un octet : au-delà, l'original l'aurait rognée.
    let trop = vec![Reglage { id: 1, value: 1 }; 90];
    assert_eq!(boisson::trame(1, 1, Mode::Preparer, Action::Preparer, &trop), Err(Refus::TropLong));
}

#[test]
fn les_proprietes_se_lisent_comme_typescript() {
    let r = reference();
    let mut refusees = 0;
    for c in r["proprietes"].as_array().unwrap() {
        let lue = recettes::decoder(c["nom"].as_str().unwrap(), c["valeur"].as_str().unwrap());
        refusees += usize::from(lue.is_err());
        let obtenue = lue.ok().flatten().map(|l| {
            let mut data = l.data;
            data.insert("kind".into(), l.genre.into());
            data
        });
        assert_eq!(json!(obtenue), c["attendu"], "{}", c["nom"]);
    }
    assert!(refusees >= 11);
    for f in r["familles"].as_array().unwrap() {
        let nom = f[0].as_str().unwrap();
        assert_eq!(json!(recettes::famille(nom)), f[1], "{nom}");
        if let Some(p) = f[2].as_u64() {
            assert!(recettes::ordres(p.try_into().unwrap()).iter().any(|o| o == nom), "{nom}");
        }
        let absente = recettes::decoder(nom, "").unwrap().unwrap();
        assert_eq!(json!(absente.data), json!({ "absent": true }));
    }
    assert_eq!(recettes::decoder("d001_rec_espresso", "").unwrap(), None);
    assert_eq!(recettes::decoder("device_connected", "1787407876").unwrap(), None);
}

/// Toute trame bien formée se décode sans jamais lire hors de ses octets.
#[test]
fn aucune_longueur_ne_fait_paniquer() {
    for commande in [0xb0, 0xa6, 0xa4, 0xaa, 0xa8, 0xa1] {
        for taille in 4..=60_u8 {
            for remplissage in [0, 1, 9, 255] {
                let mut t = vec![remplissage; usize::from(taille)];
                t[..4].copy_from_slice(&[0xd0, taille - 1, commande, 0xf0]);
                let fin = t.len() - 2;
                let crc = coffeelink_core::ecam::crc(&t).to_be_bytes();
                t[fin..].copy_from_slice(&crc);
                assert!(trame_entiere(&t).is_ok());
                let valeur = coffeelink_core::ecam::valeur_datapoint(&t, 0);
                for nom in ["p", recettes::SERIE] {
                    let _ = recettes::decoder(nom, &valeur);
                }
            }
        }
    }
}

fn borne(id: u8, min: u16, def: u16, max: u16) -> Borne {
    Borne { info: info(id), min, def, max }
}

fn reglage(id: u8, value: u16) -> Reglage {
    Reglage { id, value }
}

#[test]
fn une_valeur_hors_de_ce_que_la_machine_declare_ne_part_jamais() {
    let c = catalogue(None);
    let espresso = c.boisson(1).unwrap();
    let bornes = [borne(1, 20, 40, 180), borne(2, 0, 3, 5)];
    let verifier = |profil, bornes, reglages: &[Reglage]| boisson::verifier(espresso, profil, 5, bornes, reglages);

    verifier(1, Some(&bornes), &[reglage(1, 20), reglage(2, 5)]).unwrap();
    verifier(5, None, &[]).unwrap();
    for (profil, reglages, attendu) in [
        (0, vec![], Refus::Profil(0, 5)),
        (6, vec![], Refus::Profil(6, 5)),
        (1, vec![reglage(9, 100)], Refus::Parametre(9, 1)),
        (1, vec![reglage(1, 40), reglage(1, 40)], Refus::Double(1)),
        (1, vec![reglage(8, 1)], Refus::BornesInconnues),
    ] {
        assert_eq!(verifier(profil, Some(&bornes), &reglages), Err(attendu));
    }
    for (id, valeur) in [(1, 0), (1, 19), (1, 181), (2, 6), (2, 255)] {
        let refus = verifier(1, Some(&bornes), &[reglage(id, valeur)]);
        assert!(matches!(refus, Err(Refus::HorsBornes { .. })), "{id}={valeur}");
    }
    assert_eq!(verifier(1, None, &[reglage(1, 40)]), Err(Refus::BornesInconnues));
}

#[test]
fn un_ingredient_ne_se_retire_que_si_la_machine_le_permet() {
    let r = reference();
    let cas = r["composables"].as_array().unwrap();
    for c in cas {
        let lue = recettes::decoder("p", c["valeur"].as_str().unwrap()).unwrap().unwrap();
        let bornes = recettes::bornes_rangees(&lue.data).unwrap();
        assert_eq!(json!(boisson::composable(&bornes)), c["attendu"]);
    }
    assert!(cas.iter().any(|c| c["attendu"] == true) && cas.iter().any(|c| c["attendu"] == false));

    let c = catalogue(None);
    let bornes = [borne(1, 40, 0, 240), borne(2, 0, 3, 5), borne(9, 60, 0, 460), borne(12, 0, 0, 1)];
    let sans_lait = [reglage(1, 40), reglage(2, 3), reglage(9, 0)];
    let marquee = [reglage(9, 0), reglage(12, 255)];
    let (mug, perso) = (c.boisson(26).unwrap(), c.boisson(230).unwrap());
    boisson::verifier(mug, 1, 5, Some(&bornes), &sans_lait).unwrap();
    boisson::verifier(perso, 1, 5, Some(&bornes), &marquee).unwrap();
    boisson::verifier(mug, 1, 5, Some(&bornes), &marquee).unwrap_err();
}

#[test]
fn le_lait_d_abord_vaut_aussi_quand_la_demande_le_tait() {
    let c = catalogue(None);
    let boisson = |id| c.boisson(id).unwrap();
    let borne = |def| [Borne { info: info(12), min: 0, def, max: 1 }];
    let action =
        |id, bornes: Option<&[Borne]>, reglages: &[Reglage]| Action::de_preparation(boisson(id), bornes, reglages);
    for id in [10, 15, 24, 25] {
        assert_eq!(action(id, None, &[]), Action::PreparerInverse, "boisson {id}, bornes jamais lues");
    }
    assert_eq!(action(7, None, &[]), Action::Preparer);
    // Ce que la machine déclare l'emporte, et ce qu'on demande l'emporte sur tout.
    assert_eq!(action(7, Some(&borne(1)), &[]), Action::PreparerInverse);
    assert_eq!(action(10, Some(&borne(0)), &[]), Action::Preparer);
    assert_eq!(action(7, Some(&borne(1)), &[Reglage { id: 12, value: 0 }]), Action::Preparer);
}
