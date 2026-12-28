//! L'ordonnanceur, rejoué contre celui de la version TypeScript (`scripts/generer-fixtures.mjs`).
#![allow(clippy::unwrap_used)]

use coffeelink_core::parametres::{self, ReponseInvalide};
use coffeelink_core::taches::{AServir, Attente, Etat, Evenement, FILE_MAX, File, Genre, Pas, Rang, Tache, VueFile};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Scenario {
    vue: Value,
    etapes: Vec<Etape>,
}

#[derive(Deserialize)]
struct Etape {
    a: u64,
    enfiler: Option<TacheRef>,
    #[serde(default)]
    servir: bool,
    propriete: Option<String>,
    reponse: Option<u8>,
    #[serde(default)]
    tic: bool,
    annuler: Option<String>,
    rend: String,
    etat: Option<String>,
}

#[derive(Deserialize)]
struct TacheRef {
    label: String,
    rang: u8,
    cle: Option<String>,
    genre: String,
    pas: Vec<PasRef>,
}

#[derive(Deserialize)]
struct PasRef {
    nom: String,
    ms: u64,
    r#type: Option<String>,
    cmd: Option<u8>,
}

fn tache(t: TacheRef) -> Tache {
    let rang = [Rang::Urgent, Rang::Commande, Rang::Lecture, Rang::LectureBasse][usize::from(t.rang)];
    let genre = if t.genre == "lecture" { Genre::Lecture } else { Genre::Commande };
    let pas = t.pas.into_iter().map(|p| {
        let trame = "AAA=".to_owned();
        let attente = match p.r#type.as_deref() {
            None => Attente::Propriete,
            Some("reponse") => Attente::Reponse { trame, commande: p.cmd.unwrap() },
            _ => Attente::Fenetre { trame },
        };
        Pas::new(p.nom, attente, p.ms)
    });
    let tache = Tache::new(t.label, rang, genre, pas.collect());
    match t.cle {
        Some(cle) => tache.avec_cle(cle),
        None => tache,
    }
}

fn texte(v: impl serde::Serialize) -> String {
    match serde_json::to_value(v).unwrap() {
        Value::Null => String::new(),
        Value::String(s) => s,
        v => v.to_string(),
    }
}

fn resume(v: &VueFile) -> String {
    let vives = v.encours.iter().chain(&v.attente).map(|t| {
        let pas = t.pas_courant.as_deref().unwrap_or_default();
        let (etat, rang) = (texte(t.etat), texte(t.rang));
        format!("{}/{etat}/{rang}/{}/{}/{}/{pas}/{}", t.id, t.faits, t.total, t.non_lus, t.repris)
    });
    let finies = v
        .finies
        .iter()
        .map(|t| format!("{}/{}/{}/{}", t.id, texte(t.etat), t.repetitions, t.motif.as_deref().unwrap_or_default()));
    format!("{} | {}", vives.collect::<Vec<_>>().join(" "), finies.collect::<Vec<_>>().join(" "))
}

fn dire(e: &Evenement) -> String {
    match e {
        Evenement::Muette { id, restantes, .. } => format!("muette {id} {restantes}"),
        Evenement::Repris { id, pas } => format!("repris {id} {pas}"),
        Evenement::Perdu { id, pas } => format!("perdu {id} {pas}"),
        Evenement::Finie { id, etat, motif, .. } => {
            format!("{} {id} {}", texte(etat), motif.as_deref().unwrap_or_default())
        }
    }
}

fn jouer(file: &mut File, e: &mut Etape) -> String {
    if let Some(t) = e.enfiler.take() {
        return match file.enfiler(tache(t), e.a) {
            Ok(r) => format!("{} {}{}", r.id, r.position, if r.fusionnee { " fusion" } else { "" }),
            Err(_) => "pleine".into(),
        };
    }
    if e.servir {
        return match file.a_servir(e.a) {
            AServir::Pas { tache, pas } => format!("{tache} {}", pas.nom),
            AServir::Soutien => "soutien".into(),
            AServir::Rien => "rien".into(),
        };
    }
    if let Some(nom) = &e.propriete {
        return file.propriete_recue(nom, e.a).to_string();
    }
    if let Some(commande) = e.reponse {
        return file.reponse_recue(commande, e.a).to_string();
    }
    if e.tic {
        return file.tic(e.a).iter().map(dire).collect::<Vec<_>>().join(", ");
    }
    file.annuler(e.annuler.as_deref(), "demandé", e.a).to_string()
}

#[test]
fn suit_pas_a_pas_l_ordonnanceur_typescript() {
    let scenarios: Vec<Scenario> = serde_json::from_str(include_str!("../../../fixtures/taches.json")).unwrap();
    let mut vus = std::collections::BTreeSet::new();
    for (s, scenario) in scenarios.into_iter().enumerate() {
        let mut file = File::default();
        let mut attendu = String::new();
        for (i, mut etape) in scenario.etapes.into_iter().enumerate() {
            let rendu = jouer(&mut file, &mut etape);
            assert_eq!(rendu, etape.rend, "scénario {s}, étape {i}");
            attendu = etape.etat.unwrap_or(attendu);
            assert_eq!(resume(&file.vue()), attendu, "scénario {s}, étape {i}");
            vus.extend(rendu.split(' ').map(str::to_owned));
        }
        assert_eq!(serde_json::to_value(file.vue()).unwrap(), scenario.vue, "scénario {s}");
    }
    // Sans ces cas, l'accord ne prouverait pas grand-chose.
    for cas in ["muette", "repris", "perdu", "faite", "interrompue", "echouee", "fusion", "pleine", "soutien"] {
        assert!(vus.contains(cas), "aucun scénario ne passe par « {cas} »");
    }
}

fn commande(nom: &str, rang: Rang) -> Tache {
    let fenetre = Pas::new(nom, Attente::Fenetre { trame: "AAA=".into() }, 75_000);
    Tache::new(nom, rang, Genre::Commande, vec![fenetre])
}

#[test]
fn un_arret_passe_file_pleine_et_coupe_une_preparation() {
    let mut file = File::default();
    for i in 0..FILE_MAX {
        file.enfiler(commande(&format!("Café {i}"), Rang::Commande), 0).unwrap();
    }
    file.enfiler(commande("Un de trop", Rang::Commande), 0).unwrap_err();
    assert!(matches!(file.a_servir(0), AServir::Pas { tache: "Café 0", .. }));
    assert_eq!(file.enfiler(commande("Arrêt", Rang::Urgent), 1_000).unwrap().position, 0);
    assert!(matches!(file.a_servir(1_000), AServir::Pas { tache: "Arrêt", .. }));
}

#[test]
fn un_arret_annule_les_preparations_qui_ne_sont_pas_parties() {
    let cafe = |nom| commande(nom, Rang::Commande).qui_prepare(1);
    let mut file = File::default();
    file.enfiler(cafe("Servi"), 0).unwrap();
    assert!(matches!(file.a_servir(0), AServir::Pas { tache: "Servi", .. }));
    file.enfiler(cafe("En attente"), 0).unwrap();
    file.enfiler(commande("Allumer", Rang::Commande), 0).unwrap();
    file.enfiler(commande("Arrêt", Rang::Urgent), 1_000).unwrap();
    let vue = file.vue();
    let restantes: Vec<_> = vue.encours.iter().chain(&vue.attente).map(|t| t.label.as_str()).collect();
    assert_eq!(restantes, ["Arrêt", "Servi", "Allumer"]);
    assert_eq!((vue.finies[0].label.as_str(), vue.finies[0].etat), ("En attente", Etat::Annulee));

    // Déjà en tête, mais la machine n'est pas encore venue la chercher.
    let mut file = File::default();
    file.enfiler(cafe("En tête"), 0).unwrap();
    file.tic(10);
    file.enfiler(commande("Arrêt", Rang::Urgent), 20).unwrap();
    assert!(matches!(file.a_servir(30), AServir::Pas { tache: "Arrêt", .. }));
    assert_eq!(file.vue().total, 1);
}

#[test]
fn une_commande_servie_n_est_jamais_renvoyee() {
    let mut file = File::default();
    file.enfiler(commande("Café", Rang::Commande), 0).unwrap();
    assert!(matches!(file.a_servir(0), AServir::Pas { .. }));
    for a in (2_000..=74_000).step_by(2_000) {
        assert_eq!(file.a_servir(a), AServir::Soutien);
        assert_eq!(file.tic(a), []);
        file.contact(a);
    }
    let fin = file.tic(75_001);
    assert!(matches!(&fin[..], [Evenement::Finie { etat: Etat::Faite, .. }]), "{fin:?}");
    assert_eq!(file.a_servir(76_000), AServir::Rien);
}

#[test]
fn les_parametres_se_demandent_et_se_lisent_comme_typescript() {
    let r: Value = serde_json::from_str(include_str!("../../../fixtures/parametres.json")).unwrap();
    for d in r["demandes"].as_array().unwrap() {
        let (id, quantite) = (d["id"].as_u64().unwrap(), d["qty"].as_u64().unwrap());
        let trame = parametres::demande(id.try_into().unwrap(), quantite.try_into().unwrap());
        assert_eq!(json!(trame), d["trame"]);
    }
    for c in r["reponses"].as_array().unwrap() {
        assert_eq!(json!(parametres::decoder(c["valeur"].as_str().unwrap()).unwrap()), c["attendu"]);
    }
    // Un octet changé, une trame coupée, une autre commande : jamais de compteurs plausibles et faux.
    assert!(matches!(parametres::decoder("0AuiDwu4AAAjki7A"), Err(ReponseInvalide::Trame(_))));
    assert!(matches!(parametres::decoder("0AuiDwu4AAAj"), Err(ReponseInvalide::Trame(_))));
    assert!(matches!(parametres::decoder("0BJ1DwIAAQgABwAAAAAAAADOZw=="), Err(ReponseInvalide::Commande(0x75))));
}
