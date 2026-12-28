//! Compteurs, sommes de contrôle, journal et présence, face à une machine simulée.
#![allow(clippy::unwrap_used)]

use std::net::SocketAddr;
use std::sync::mpsc::{self, Receiver};

use coffeelink_core::session::{Echange, Role, SessionLan};
use coffeelink_runtime::protocole_grains::PROPRIETE_SYNC;
use coffeelink_runtime::{Config, ConfigMachine, Contenu, Donnee, Generation, Presence, Refus, Releve, Runtime};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

const CLE: &str = "Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=";
/// La seule réponse `0xA2` réelle connue : compteur 3000 = 9105.
const COMPTEUR: &str = "0AuiDwu4AAAjkS7A";

/// En lecture seule : rien de ce qui est essayé ici ne doit en demander plus.
fn lancer(port: u16) -> (Runtime, Receiver<Donnee>) {
    let config = Config { serveur_ip: Some("127.0.0.1".into()), port: 0, machine_source: None, commandes: false };
    let machine = ConfigMachine {
        id: "m1".into(),
        label: None,
        ip: Some("127.0.0.1".into()),
        port,
        dsn: None,
        cle_lan: CLE.into(),
        cle_lan_id: Some(42),
        generation: Generation::Classic,
    };
    let (depot, donnees) = mpsc::channel();
    (Runtime::new(config, [machine], &depot), donnees)
}

struct Simulee {
    flux: TcpStream,
    session: SessionLan,
}

impl Simulee {
    async fn connecter(adresse: SocketAddr) -> Self {
        let mut flux = TcpStream::connect(("127.0.0.1", adresse.port())).await.unwrap();
        let demande = json!({ "key_exchange": {
            "ver": 1, "proto": 1, "key_id": 42, "random_1": "abcdefghijklmnop", "time_1": 123_456,
        } });
        let r = appeler(&mut flux, "POST", "key_exchange.json", &demande.to_string()).await;
        let r: Value = serde_json::from_str(&r).unwrap();
        let echange = Echange {
            cle_lan: CLE.as_bytes(),
            random1: "abcdefghijklmnop",
            random2: r["random_2"].as_str().unwrap(),
            time1: "123456",
            time2: &r["time_2"].to_string(),
        };
        Self { flux, session: SessionLan::new(&echange, Role::Device) }
    }

    /// Ce que le serveur demande : les premiers octets de la trame, ou la propriété à envoyer.
    async fn visiter(&mut self) -> String {
        let corps = appeler(&mut self.flux, "GET", "commands.json", "").await;
        let clair = self.session.decapsuler(&serde_json::from_str(&corps).unwrap()).unwrap();
        let clair: Value = serde_json::from_str(&clair).unwrap();
        if let Some(ressource) = clair["data"]["cmds"][0]["cmd"]["resource"].as_str() {
            return ressource.to_owned();
        }
        let p = &clair["data"]["properties"][0]["property"];
        match p["name"].as_str() {
            Some("device_connected") => "présence".into(),
            _ => p["value"].as_str().unwrap_or_default().chars().take(8).collect(),
        }
    }

    async fn pousser(&mut self, nom: &str, valeur: &str) {
        let charge = json!({ "properties": [{ "property": { "name": nom, "value": valeur } }] }).to_string();
        let corps = self.session.encapsuler(&charge);
        let accuse = appeler(&mut self.flux, "POST", "property/datapoint.json", &corps).await;
        self.session.decapsuler(&serde_json::from_str(&accuse).unwrap()).unwrap();
    }
}

async fn appeler(flux: &mut TcpStream, methode: &str, chemin: &str, corps: &str) -> String {
    let requete =
        format!("{methode} /local_lan/{chemin} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{corps}", corps.len());
    flux.write_all(requete.as_bytes()).await.unwrap();
    let mut recu = Vec::new();
    loop {
        assert_ne!(flux.read_buf(&mut recu).await.unwrap(), 0, "connexion fermée");
        let texte = String::from_utf8_lossy(&recu);
        let Some((tete, corps)) = texte.split_once("\r\n\r\n") else { continue };
        let taille = tete.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().parse::<usize>().unwrap();
        if corps.len() >= taille {
            return corps.to_owned();
        }
    }
}

/// Une réponse `0xA3` valide des vecteurs de référence, à cinq profils.
fn sommes() -> String {
    let r: Value = serde_json::from_str(include_str!("../../../fixtures/compteurs.json")).unwrap();
    let trames = r["sommes"]["trames"].as_array().unwrap();
    trames.iter().find(|t| t["attendu"]["size"] == 5).unwrap()["valeur"].as_str().unwrap().to_owned()
}

fn proprietes(donnees: &Receiver<Donnee>) -> Vec<(String, &'static str, Value)> {
    let lues = donnees.try_iter().filter_map(|d| match d.contenu {
        Contenu::Propriete { nom, lue } => Some((nom, lue.genre, Value::Object(lue.data))),
        _ => None,
    });
    lues.collect()
}

#[tokio::test]
async fn les_mesures_des_grains_se_lisent_dans_la_meme_tache() {
    let (rt, _donnees) = lancer(1);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    rt.lire_statistiques(None, &[(3000, 1)], true).unwrap();
    assert!(!rt.lire_statistiques(None, &[(3000, 1)], false).unwrap().fusionnee, "ce n'est pas la même demande");
    let releve = || Releve::de(&rt.vue().machines[0].file);
    assert_eq!(releve(), None, "rien ne commence avant la première visite");

    assert_eq!(machine.visiter().await, "présence");
    assert_eq!(machine.visiter().await, "DQiiDwu4");
    assert_eq!(releve(), Some(Releve { reste: 2, total: 2 }));
    machine.pousser("data_response", COMPTEUR).await;
    assert_eq!(releve(), Some(Releve { reste: 1, total: 2 }));
    assert_eq!(machine.visiter().await, format!("property.json?name={PROPRIETE_SYNC}"));
}

#[tokio::test]
async fn un_compteur_nomme_est_lu_absent_ou_illisible() {
    let (rt, donnees) = lancer(1);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    let noms = ["d553_water_tot_qty", "d702_tot_bev_other", "d732_tot_mug_cold"];
    rt.lire_compteurs_nommes(None, "app", &noms).unwrap();
    assert_eq!(machine.visiter().await, "présence");
    for (nom, valeur) in noms.into_iter().zip(["2469000", "abc", ""]) {
        assert_eq!(machine.visiter().await, format!("property.json?name={nom}"));
        machine.pousser(nom, valeur).await;
    }
    let attendues = [
        json!({ "value": 2_469_000, "breakdown": null, "brut": "2469000" }),
        json!({ "illisible": true, "brut": "abc" }),
        json!({ "absent": true }),
    ];
    let attendues: Vec<_> = noms.into_iter().zip(attendues).map(|(n, d)| (n.to_owned(), "counter", d)).collect();
    assert_eq!(proprietes(&donnees), attendues);
}

#[tokio::test]
async fn les_sommes_de_controle_arrivent_par_la_reponse_ou_par_une_propriete() {
    let (rt, donnees) = lancer(1);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    rt.lire_sommes(None).unwrap();
    assert!(rt.lire_sommes(None).unwrap().enfilee.fusionnee);
    machine.visiter().await;
    assert!(machine.visiter().await.starts_with("DQWj8"), "0x0D 05 A3 F0");
    machine.pousser("data_response", &sommes()).await;
    // Finie, la tâche peut déjà avoir quitté `encours`.
    let file = rt.vue().machines.swap_remove(0).file;
    assert_eq!(file.encours.or_else(|| file.finies.into_iter().next()).unwrap().faits, 1);
    assert!(rt.fiche(None).unwrap().derniere_reponse.unwrap().hex.starts_with("d0 13 a3 f0"));
    machine.pousser("d999_autre", &sommes()).await;
    let lues = donnees.try_iter().filter(|d| matches!(&d.contenu, Contenu::Sommes(s) if s.size == 5));
    assert_eq!(lues.count(), 2);
}

/// La vraie machine renvoie nos demandes sous le nom `data_request`.
#[tokio::test]
async fn l_echo_de_nos_demandes_n_est_pas_une_reponse() {
    let (rt, donnees) = lancer(1);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    rt.lire_sommes(None).unwrap();
    machine.visiter().await;
    machine.visiter().await;
    let echo = coffeelink_runtime::dater(&coffeelink_core::sommes::demande());
    machine.pousser("data_request", &echo).await;
    assert_eq!(rt.vue().machines[0].file.encours.as_ref().unwrap().faits, 0);
    assert_eq!(donnees.try_iter().count(), 0);
}

#[tokio::test]
async fn une_propriete_inconnue_est_gardee_telle_quelle() {
    let (rt, donnees) = lancer(1);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    machine.pousser("d999_texte", "bonjour !").await;
    machine.pousser("d998_trame", "0AWZDwAA/////w==").await;
    machine.pousser("d997_vide", "").await;
    let attendues = [
        ("d999_texte".to_owned(), "unknown", json!({ "cmd": null, "valeur": "bonjour !" })),
        ("d998_trame".to_owned(), "unknown", json!({ "cmd": 0x99, "hex": "d0 05 99 0f 00 00" })),
    ];
    assert_eq!(proprietes(&donnees), attendues);
}

#[tokio::test]
async fn une_presence_automatique_s_abstient_et_une_presence_voulue_part() {
    let (rt, _donnees) = lancer(1);
    assert!(matches!(rt.demander_presence(None, true), Err(Refus::Impossible(_))), "port fermé");
    rt.demarrer().await.unwrap();
    let raison = |force| match rt.demander_presence(None, force).unwrap() {
        Presence::Demandee(_) => None,
        Presence::Inutile(raison, _) => Some(raison),
    };
    assert_eq!(raison(false), None);
    assert_eq!(raison(false), Some("programme en cours"));
    assert_eq!(raison(true), None);
    rt.arreter_ecoute(None).unwrap();
    assert_eq!(raison(false), Some("présence déjà demandée récemment"));
    assert!(matches!(rt.demander_presence(Some("m9"), false), Err(Refus::MachineInconnue(_))));
}

#[tokio::test]
async fn le_journal_se_rattrape_et_se_vide() {
    let (rt, _donnees) = lancer(1);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    let tout = rt.journaux(None);
    assert!(tout.complet && !tout.lignes.is_empty());
    let resumes = |depuis| {
        let j = rt.journaux(Some(depuis));
        assert!(!j.complet);
        j.lignes.iter().map(|(m, l)| (m.clone(), l.resume.clone(), l.repetitions)).collect::<Vec<_>>()
    };
    assert_eq!(resumes(tout.jusqua), []);
    // Une répétition change la ligne : elle doit être rendue de nouveau.
    machine.pousser("d997_vide", "").await;
    let avant = rt.journaux(None).jusqua;
    machine.pousser("d997_vide", "").await;
    assert_eq!(resumes(avant), [(Some("m1".to_owned()), "d997_vide absente sur ce modèle".to_owned(), 2)]);

    let effacees = rt.vider_journaux();
    assert!(effacees >= 2);
    let apres = rt.journaux(Some(avant));
    assert!(apres.complet, "qui a gardé les lignes effacées doit tout remplacer");
    assert_eq!(apres.lignes.len(), 1);
    assert!(apres.lignes[0].1.resume.starts_with(&effacees.to_string()));
}

#[tokio::test]
async fn la_sonde_ne_rend_pas_le_jeton_d_enregistrement() {
    let simulee = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (rt, _donnees) = lancer(simulee.local_addr().unwrap().port());
    let repondre = async {
        let (mut flux, _) = simulee.accept().await.unwrap();
        let mut recu = [0; 1024];
        let n = flux.read(&mut recu).await.unwrap();
        assert!(recu[..n].starts_with(b"GET /regtoken.json "));
        let corps = r#"{"regtoken":"abc123","registered":1}"#;
        let reponse = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{corps}", corps.len());
        flux.write_all(reponse.as_bytes()).await.unwrap();
    };
    let (sonde, ()) = tokio::join!(rt.interroger(None), repondre);
    let sonde = sonde.unwrap();
    assert_eq!((sonde.reachable, sonde.status), (true, Some(200)));
    assert_eq!(sonde.regtoken, Some(json!({ "regtoken": "masqué", "registered": 1 })));

    drop(simulee);
    let sonde = rt.interroger(None).await.unwrap();
    assert!(!sonde.reachable && sonde.error.is_some());
}
