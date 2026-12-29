//! L'ordonnanceur, rejoué contre celui de la version TypeScript (`scripts/generer-fixtures.mjs`).
#![allow(clippy::unwrap_used)]

use coffeelink_core::parametres::{self, ReponseInvalide};
use coffeelink_core::taches::{
    AServir, Attente, Etat, Evenement, FILE_MAX, File, Genre, Pas, Rang, Refusee, Tache, VueFile,
};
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
            AServir::Pas { tache, pas, .. } => format!("{tache} {}", pas.nom),
            AServir::Soutien(_) => "soutien".into(),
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

fn oublier(v: &mut Value, champ: &str) {
    match v {
        Value::Object(o) => {
            o.remove(champ);
            o.values_mut().for_each(|v| oublier(v, champ));
        }
        Value::Array(a) => a.iter_mut().for_each(|v| oublier(v, champ)),
        _ => {}
    }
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
        let mut vue = serde_json::to_value(file.vue()).unwrap();
        // Ajouté par cette version : inconnu de la référence.
        oublier(&mut vue, "partie");
        assert_eq!(vue, scenario.vue, "scénario {s}");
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
    // Le premier a fini de couler : le suivant peut être demandé.
    file.etat_recu(false, 0);
    file.etat_recu(true, 0);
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
        assert_eq!(file.a_servir(a), AServir::Soutien(None));
        assert_eq!(file.tic(a), []);
        file.contact(a);
    }
    let fin = file.tic(75_001);
    assert!(matches!(&fin[..], [Evenement::Finie { etat: Etat::Faite, .. }]), "{fin:?}");
    assert_eq!(file.a_servir(76_000), AServir::Rien);
}

fn cafe(nom: &str) -> Tache {
    commande(nom, Rang::Commande).qui_prepare(1)
}

fn arret() -> Tache {
    let fenetre = Pas::new("Arrêt", Attente::Fenetre { trame: "AAA=".into() }, 30_000);
    Tache::new("Arrêt", Rang::Urgent, Genre::Commande, vec![fenetre]).qui_arrete()
}

fn lecture() -> Tache {
    Tache::new("Lecture", Rang::Lecture, Genre::Lecture, vec![Pas::new("p", Attente::Propriete, 8_000)])
}

/// Fait venir la machine toutes les 2,5 s, et compte les arrêts servis.
fn visiter(file: &mut File, de: u64, a: u64) -> usize {
    let mut arrets = 0;
    for t in (de..=a).step_by(2_500) {
        file.contact(t);
        arrets += usize::from(matches!(file.a_servir(t), AServir::Pas { tache: "Arrêt", .. }));
        file.tic(t);
    }
    arrets
}

#[test]
fn un_arret_se_redit_et_n_est_reussi_que_si_la_machine_revient_au_repos() {
    let mut file = File::default();
    file.enfiler(arret(), 0).unwrap();
    assert_eq!(visiter(&mut file, 0, 2_500), 1);
    // Trop tôt : cet état peut dater d'avant que la boisson ne coule.
    file.etat_recu(true, 3_000);
    assert_eq!(file.vue().total, 1);
    assert_eq!(visiter(&mut file, 5_000, 5_000), 1);
    file.etat_recu(true, 6_000);
    file.tic(7_500);
    assert_eq!(file.vue().finies[0].etat, Etat::Faite);

    // Elle coule toujours : insister davantage, puis le dire.
    let mut file = File::default();
    file.enfiler(arret(), 0).unwrap();
    assert_eq!(visiter(&mut file, 0, 0), 1);
    file.etat_recu(false, 1_000);
    assert_eq!(visiter(&mut file, 2_500, 30_000), 5);
    file.tic(30_001);
    let fin = &file.vue().finies[0];
    assert_eq!((fin.etat, fin.motif.as_deref()), (Etat::Echouee, Some("la machine ne s'est pas dite au repos")));

    // Aucune nouvelle : ce n'est pas un succès.
    let mut file = File::default();
    file.enfiler(arret(), 0).unwrap();
    assert_eq!(visiter(&mut file, 0, 30_000), 3);
    file.tic(30_001);
    let fin = &file.vue().finies[0];
    assert_eq!((fin.etat, fin.motif.as_deref()), (Etat::Echouee, Some("la machine n'a pas confirmé")));
}

#[test]
fn un_arret_redemande_repart_tout_de_suite() {
    let mut file = File::default();
    let premier = file.enfiler(arret(), 0).unwrap();
    assert_eq!(visiter(&mut file, 0, 15_000), 3);
    let second = file.enfiler(arret(), 16_000).unwrap();
    assert_eq!((second.id, second.fusionnee), (premier.id, true));
    assert!(matches!(file.a_servir(16_000), AServir::Pas { tache: "Arrêt", .. }));
    file.contact(40_000);
    assert_eq!(file.tic(40_000), [], "sa fenêtre repart aussi");
}

#[test]
fn un_arret_passe_devant_une_lecture_en_vol_dont_la_reponse_compte_encore() {
    let mut file = File::default();
    file.enfiler(lecture(), 0).unwrap();
    assert!(matches!(file.a_servir(0), AServir::Pas { tache: "Lecture", .. }));
    file.enfiler(arret(), 1_000).unwrap();
    assert!(matches!(file.a_servir(2_500), AServir::Pas { tache: "Arrêt", .. }));
    assert!(file.propriete_recue("p", 3_000));
}

#[test]
fn une_machine_qui_refuse_n_est_pas_une_machine_muette() {
    // Relevé en production : 35 s de refus, puis la machine revient.
    let mut file = File::default();
    file.enfiler(lecture(), 0).unwrap();
    file.enfiler(cafe("Café"), 0).unwrap();
    for t in (0..=35_000).step_by(2_500) {
        file.signe(t);
        assert_eq!(file.tic(t), []);
    }
    assert!(matches!(file.a_servir(35_000), AServir::Pas { tache: "Café", .. }));

    // Mais un café oublié ne doit pas couler par surprise.
    let mut file = File::default();
    file.enfiler(cafe("Café"), 0).unwrap();
    for t in (0..=90_000).step_by(2_500) {
        file.signe(t);
        assert_eq!(file.tic(t), []);
    }
    assert!(matches!(&file.tic(90_001)[..], [Evenement::Muette { .. }]));

    // Un arrêt attend aussi longtemps, même sans aucune réponse.
    let mut file = File::default();
    file.enfiler(arret(), 0).unwrap();
    file.tic(0);
    assert_eq!(file.tic(60_000), []);
    assert!(matches!(&file.tic(90_001)[..], [Evenement::Muette { .. }]));
}

#[test]
fn une_commande_jamais_servie_n_a_pas_une_issue_inconnue() {
    // Relevé en production : l'espresso n'était jamais parti, l'interface disait le contraire.
    let mut file = File::default();
    file.enfiler(cafe("Café"), 0).unwrap();
    file.tic(0);
    assert_eq!(file.tic(60_000), []);
    assert!(matches!(&file.tic(60_001)[..], [Evenement::Muette { .. }]));
    assert_eq!(file.vue().finies[0].etat, Etat::Annulee);
    assert!(matches!(file.a_servir(61_000), AServir::Rien));

    // Servie, délogée par un arrêt, puis plus de nouvelles : elle a pu agir, même si rien ne coule.
    let mut file = File::default();
    let pas = vec![Pas::new("Allumer", Attente::Fenetre { trame: "AAA=".into() }, 75_000)];
    file.enfiler(Tache::new("Allumer", Rang::Commande, Genre::Commande, pas), 0).unwrap();
    file.a_servir(0);
    file.enfiler(arret(), 1_000).unwrap();
    file.tic(1_000);
    assert!(matches!(&file.tic(91_001)[..], [Evenement::Muette { restantes: 1, .. }]));
    let parties: Vec<_> = file.vue().finies.into_iter().map(|t| (t.label, t.partie)).collect();
    assert_eq!(parties, [("Allumer".into(), true), ("Arrêt".into(), false)]);

    // Servie, puis plus de nouvelles : elle coule peut-être.
    let mut file = File::default();
    file.enfiler(cafe("Café"), 0).unwrap();
    file.a_servir(0);
    assert!(matches!(&file.tic(25_001)[..], [Evenement::Muette { .. }]));
    assert_eq!(file.vue().finies[0].etat, Etat::Echouee);
}

#[test]
fn une_seule_boisson_a_la_fois() {
    let mut file = File::default();
    file.etat_recu(true, 0);
    file.enfiler(cafe("Un"), 0).unwrap();
    assert_eq!(file.enfiler(cafe("Deux"), 0), Err(Refusee::DejaEnPreparation));
    file.a_servir(1_000);
    // Encore au repos : elle n'a pas commencé, ce n'est pas qu'elle a fini.
    file.etat_recu(true, 2_000);
    assert_eq!(file.enfiler(cafe("Deux"), 2_000), Err(Refusee::DejaEnPreparation));
    file.etat_recu(false, 5_000);
    assert_eq!(file.enfiler(cafe("Deux"), 5_000), Err(Refusee::DejaEnPreparation));
    file.etat_recu(true, 40_000);
    file.enfiler(cafe("Deux"), 40_000).unwrap();
}

#[test]
fn le_dernier_arret_et_la_derniere_boisson_restent_visibles() {
    let mut file = File::default();
    file.enfiler(cafe("Café"), 0).unwrap();
    file.a_servir(0);
    file.enfiler(arret(), 1_000).unwrap();
    for i in 0..8 {
        let pas = vec![Pas::new("p", Attente::Propriete, 8_000)];
        file.enfiler(Tache::new(format!("Lecture {i}"), Rang::Lecture, Genre::Lecture, pas), 1_000).unwrap();
    }
    file.tic(1_000);
    assert!(matches!(&file.tic(91_001)[..], [Evenement::Muette { .. }]));
    let finies: Vec<_> = file.vue().finies.into_iter().map(|t| t.label).collect();
    assert_eq!(finies.len(), 5);
    assert!(finies.contains(&"Arrêt".into()) && finies.contains(&"Café".into()), "{finies:?}");
}

#[test]
fn une_boisson_partie_n_est_jamais_dite_annulee() {
    let mut file = File::default();
    file.enfiler(cafe("Servi"), 0).unwrap();
    file.a_servir(0);
    // Le premier a fini de couler : le suivant peut être demandé.
    file.etat_recu(false, 0);
    file.etat_recu(true, 0);
    file.enfiler(cafe("En attente"), 0).unwrap();
    assert_eq!(file.annuler(None, "écoute arrêtée", 1_000), 2);
    let etats: Vec<_> = file.vue().finies.iter().map(|t| (t.label.clone(), t.etat)).collect();
    assert_eq!(etats, [("En attente".into(), Etat::Annulee), ("Servi".into(), Etat::Echouee)]);

    file.enfiler(lecture(), 2_000).unwrap();
    file.enfiler(arret(), 2_000).unwrap();
    assert_eq!(file.annuler_sauf_arret("écoute arrêtée", 3_000), 1);
    assert!(file.urgence(), "l'arrêt reste à servir");
}

#[test]
fn le_dernier_profil_choisi_l_emporte() {
    let profil = |n: u8| commande(&format!("Profil {n}"), Rang::Commande).avec_cle(format!("profil:{n}")).exclusive();
    let mut file = File::default();
    file.enfiler(cafe("Café"), 0).unwrap();
    file.a_servir(0);
    for n in [1, 2, 1] {
        file.enfiler(profil(n), 0).unwrap();
    }
    let restants: Vec<_> = file.vue().attente.iter().map(|t| t.label.clone()).collect();
    assert_eq!(restants, ["Profil 1"]);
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
