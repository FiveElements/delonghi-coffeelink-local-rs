//! Les profils de grains, face à une machine simulée sur la boucle locale.
#![allow(clippy::unwrap_used)]

use std::net::SocketAddr;
use std::sync::mpsc::{self, Receiver};

use coffeelink_core::session::{Echange, Role, SessionLan};
use coffeelink_runtime::protocole_grains::{Emplacement, PROPRIETE_SYNC, Reglages};
use coffeelink_runtime::{Balayage, Config, ConfigMachine, Contenu, Donnee, Generation, Refus, Runtime};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

const CLE: &str = "Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=";

fn lancer(commandes: bool, generation: Generation) -> (Runtime, Receiver<Donnee>) {
    let config = Config { serveur_ip: Some("127.0.0.1".into()), port: 0, machine_source: None, commandes };
    let machine = ConfigMachine {
        id: "m1".into(),
        label: None,
        ip: Some("127.0.0.1".into()),
        port: 1,
        dsn: None,
        cle_lan: CLE.into(),
        cle_lan_id: Some(42),
        generation,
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

/// Une réponse valide de la fixture : le premier profil, et le premier relevé réel.
fn reponses() -> (String, String) {
    let r: Value = serde_json::from_str(include_str!("../../../fixtures/grains.json")).unwrap();
    let valeur = |liste: &str, i: usize| r[liste][i]["valeur"].as_str().unwrap().to_owned();
    (valeur("profils", 2), valeur("synchros", 0))
}

#[tokio::test]
async fn un_balayage_avance_aux_reponses_de_la_machine() {
    let (rt, donnees) = lancer(false, Generation::Classic);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    rt.lire_grains(None, 2, 3).unwrap();
    assert!(rt.lire_grains(None, 2, 3).unwrap().fusionnee, "deux clics, un seul balayage");
    let balayage = || Balayage::de(&rt.vue().machines[0].file);
    assert_eq!(balayage(), Some(Balayage { premier: 2, suivant: 2, dernier: 3 }));

    let (profil, synchro) = reponses();
    assert_eq!(machine.visiter().await, "présence");
    assert_eq!(machine.visiter().await, "DQa68AL9", "0x0D 06 BA F0 02");
    machine.pousser("d252_beansystem_2", "AAAA").await;
    assert_eq!(balayage().unwrap().suivant, 2, "une valeur quelconque ne fait pas avancer");
    machine.pousser("d252_beansystem_2", &profil).await;
    assert_eq!(balayage().unwrap().suivant, 3);
    machine.visiter().await;
    machine.pousser("d253_beansystem_3", &profil).await;
    assert_eq!(machine.visiter().await, format!("property.json?name={PROPRIETE_SYNC}"));
    machine.pousser(PROPRIETE_SYNC, &synchro).await;
    // Finie, la tâche peut déjà avoir quitté `encours`.
    let file = rt.vue().machines.swap_remove(0).file;
    assert_eq!(file.encours.or_else(|| file.finies.into_iter().next()).unwrap().faits, 3);

    // La valeur quelconque est gardée à part, sans passer pour un profil.
    let contenus: Vec<_> =
        donnees.try_iter().map(|d| d.contenu).filter(|c| !matches!(c, Contenu::Propriete { .. })).collect();
    let [Contenu::Grain { propriete, profil }, Contenu::Grain { .. }, Contenu::SynchroGrains(synchro)] = &contenus[..]
    else {
        panic!("{contenus:?}")
    };
    assert_eq!((propriete.as_str(), profil.index, synchro.choisi), ("d252_beansystem_2", 2, 3));
}

#[tokio::test]
async fn une_commande_ne_part_qu_une_fois_puis_se_verifie() {
    let (rt, _donnees) = lancer(true, Generation::Classic);
    let mut machine = Simulee::connecter(rt.demarrer().await.unwrap()).await;
    rt.choisir_grain(None, Emplacement::new(2).unwrap()).unwrap();
    assert_eq!(machine.visiter().await, "présence");
    assert!(machine.visiter().await.starts_with("DQa58"), "0x0D 06 B9 F0");
    for _ in 0..2 {
        assert!(machine.visiter().await.starts_with("DQV1"), "ensuite, seulement la demande d'état");
    }
    let file = rt.vue().machines[0].file.clone();
    assert_eq!((file.total, file.attente[0].label.as_str()), (2, "Vérification du profil 2"));
}

#[tokio::test]
async fn sans_autorisation_ou_sur_une_striker_rien_ne_s_ecrit() {
    let emplacement = Emplacement::new(1).unwrap();
    let reglages = Reglages::new(4, 3, 3).unwrap();
    let (rt, _donnees) = lancer(false, Generation::Classic);
    rt.demarrer().await.unwrap();
    assert!(matches!(rt.choisir_grain(None, emplacement), Err(Refus::Impossible(_))));
    assert!(matches!(rt.ecrire_grain(None, emplacement, "x", reglages, true), Err(Refus::Impossible(_))));
    assert_eq!(rt.vue().machines[0].file.total, 0, "pas même la vérification");

    let (rt, _donnees) = lancer(true, Generation::Striker);
    rt.demarrer().await.unwrap();
    assert!(matches!(rt.ecrire_grain(None, emplacement, "x", reglages, true), Err(Refus::Impossible(_))));
    assert_eq!(rt.vue().machines[0].file.total, 0);
}
