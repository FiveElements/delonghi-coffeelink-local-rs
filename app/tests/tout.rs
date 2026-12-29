//! Un seul exécutable pour tous les tests HTTP : chacun relierait sinon tout le framework.
//! Un nouveau fichier de `tests/` se déclare ici. `cargo test -p coffeelink machines::` n'en joue qu'un.
#![allow(clippy::unwrap_used)]

mod api;
mod boissons;
mod ecritures;
mod grains;
mod machines;
mod mcp;
mod sante;
mod systeme;

#[test]
fn aucun_fichier_de_test_n_est_oublie() {
    let declares = include_str!("tout.rs");
    for fichier in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests")).unwrap() {
        let nom = fichier.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned();
        assert!(nom == "tout" || declares.contains(&format!("\nmod {nom};")), "tests/{nom}.rs n'est pas déclaré");
    }
}
