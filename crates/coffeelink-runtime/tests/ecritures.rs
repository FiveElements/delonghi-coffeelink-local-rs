//! Les écritures persistantes, face à une machine simulée qui n'offre qu'une visite par session.
#![allow(clippy::unwrap_used)]

use std::sync::mpsc::{self, Receiver};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD as STANDARD;
use coffeelink_core::reglages::preparer;
use coffeelink_core::session::{Echange, Role, SessionLan};
use coffeelink_runtime::{Config, ConfigMachine, Contenu, Donnee, Generation, Refus, Runtime};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

const CLE: &str = "Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=";

fn lancer(commandes: bool) -> (Runtime, Receiver<Donnee>) {
    let config = Config { serveur_ip: Some("127.0.0.1".into()), port: 0, machine_source: None, commandes };
    let machine = ConfigMachine {
        id: "m1".into(),
        label: None,
        ip: Some("127.0.0.1".into()),
        port: 1,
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
    async fn connecter(rt: &Runtime) -> Self {
        let port = rt.demarrer().await.unwrap().port();
        let mut flux = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let session = ouvrir(&mut flux).await;
        Self { flux, session }
    }

    /// Rouvre une session, puis rend les octets d'une trame, ou le nom de ce qui est demandé.
    async fn visiter(&mut self) -> String {
        self.session = ouvrir(&mut self.flux).await;
        let corps = appeler(&mut self.flux, "GET", "commands.json", "").await;
        let clair = self.session.decapsuler(&serde_json::from_str(&corps).unwrap()).unwrap();
        let clair: Value = serde_json::from_str(&clair).unwrap();
        if let Some(ressource) = clair["data"]["cmds"][0]["cmd"]["resource"].as_str() {
            return ressource.to_owned();
        }
        let p = &clair["data"]["properties"][0]["property"];
        if p["name"] == "device_connected" {
            return "présence".into();
        }
        let octets = STANDARD.decode(p["value"].as_str().unwrap()).unwrap();
        octets[..octets.len() - 4].iter().map(|o| format!("{o:02x}")).collect()
    }

    async fn pousser(&mut self, nom: &str, valeur: &str) {
        let charge = json!({ "properties": [{ "property": { "name": nom, "value": valeur } }] }).to_string();
        let corps = self.session.encapsuler(&charge);
        let accuse = appeler(&mut self.flux, "POST", "property/datapoint.json", &corps).await;
        self.session.decapsuler(&serde_json::from_str(&accuse).unwrap()).unwrap();
    }
}

async fn ouvrir(flux: &mut TcpStream) -> SessionLan {
    let demande = json!({ "key_exchange": {
        "ver": 1, "proto": 1, "key_id": 42, "random_1": "abcdefghijklmnop", "time_1": 123_456,
    } });
    let r: Value =
        serde_json::from_str(&appeler(flux, "POST", "key_exchange.json", &demande.to_string()).await).unwrap();
    let echange = Echange {
        cle_lan: CLE.as_bytes(),
        random1: "abcdefghijklmnop",
        random2: r["random_2"].as_str().unwrap(),
        time1: "123456",
        time2: &r["time_2"].to_string(),
    };
    SessionLan::new(&echange, Role::Device)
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

/// Deux réglages, 61 = 2 et 62 = 0x01020304, suivis d'un horodatage.
fn reponse() -> String {
    let r: Value = serde_json::from_str(include_str!("../../../fixtures/reglages.json")).unwrap();
    r["reponses"][1]["valeur"].as_str().unwrap().to_owned()
}

fn libelles(rt: &Runtime) -> Vec<String> {
    let file = rt.vue().machines.swap_remove(0).file;
    file.encours.into_iter().chain(file.attente).map(|t| t.label).collect()
}

#[tokio::test]
async fn un_reglage_s_ecrit_une_fois_puis_se_relit() {
    let (rt, _donnees) = lancer(true);
    let mut machine = Simulee::connecter(&rt).await;
    let ordre = preparer("autoOff", Some(3), None, |_| true, |_| None).unwrap();
    assert!(!rt.reglages_en_cours(None).unwrap());
    rt.ecrire_reglage(None, &ordre).unwrap();
    assert!(rt.reglages_en_cours(None).unwrap());
    assert_eq!(libelles(&rt), ["Réglage « Arrêt automatique » à 3", "Réglages · relecture de « Arrêt automatique »"]);

    let trame: String = ordre.trame().iter().map(|o| format!("{o:02x}")).collect();
    let mut servies = Vec::new();
    for _ in 0..8 {
        servies.push(machine.visiter().await);
    }
    assert_eq!(servies.iter().filter(|t| **t == trame).count(), 1, "{servies:?}");
    assert!(!servies.iter().any(|t| t.contains("d282")), "la relecture attend la fin de la présence");
}

#[tokio::test]
async fn les_reglages_arrivent_par_propriete_ou_par_trame() {
    let (rt, donnees) = lancer(false);
    let mut machine = Simulee::connecter(&rt).await;
    assert_eq!(rt.lire_reglages(None, true).unwrap().len(), 2);
    assert_eq!(machine.visiter().await, "présence");
    for nom in ["d283_mchn_sett_water", "d281_mchn_sett_temp", "d282_mchn_sett_aoff", "d284_mchn_sett_user_conf"] {
        let demande = match machine.visiter().await.as_str() {
            "présence" => machine.visiter().await,
            demande => demande.to_owned(),
        };
        assert_eq!(demande, format!("property.json?name={nom}"));
        machine.pousser(nom, &reponse()).await;
    }
    let mut demande = machine.visiter().await;
    while demande.starts_with("présence") || demande.starts_with("0d0575") {
        demande = machine.visiter().await;
    }
    assert_eq!(demande, "0d08950f0040020387");
    // L'écho de cette demande n'est pas sa réponse.
    let echo = STANDARD.encode([0x0d, 0x08, 0x95, 0x0f, 0, 0x40, 2, 3, 0x87, 0, 0, 0, 0]);
    machine.pousser("data_request", &echo).await;
    assert!(rt.reglages_en_cours(None).unwrap());
    machine.pousser("data_response", &reponse()).await;

    let recus: Vec<_> = donnees
        .try_iter()
        .map(|d| match d.contenu {
            Contenu::Reglages { propriete, releve, .. } => (propriete.is_some(), releve),
            autre => panic!("{autre:?}"),
        })
        .collect();
    let releve = vec![(61, 2), (62, 0x0102_0304)];
    let attendus: Vec<_> = [true, true, true, true, false].map(|p| (p, releve.clone())).into();
    assert_eq!(recus, attendus);
    assert!(rt.derniere_reponse(None).unwrap().unwrap().hex.starts_with("d0 0f 95 0f"));
}

#[tokio::test]
async fn un_transfert_envoie_ses_deux_trames_dans_l_ordre() {
    let (rt, _donnees) = lancer(true);
    let mut machine = Simulee::connecter(&rt).await;
    rt.ecrire(None, "Transfert", &[("un", &[0x0d, 1, 2]), ("deux", &[0x0d, 3, 4])]).unwrap();
    let file = rt.vue().machines.swap_remove(0).file;
    assert_eq!((file.total, file.attente.iter().chain(&file.encours).next().unwrap().total), (1, 2));
    let mut servies = Vec::new();
    for _ in 0..4 {
        servies.push(machine.visiter().await);
    }
    assert_eq!(servies[1], "0d0102");
    assert!(!servies.contains(&"0d0304".to_owned()), "la seconde attend la fenêtre de la première");
}

#[tokio::test]
async fn sans_autorisation_rien_ne_s_ecrit() {
    let (rt, _donnees) = lancer(false);
    rt.demarrer().await.unwrap();
    let ordre = preparer("autoOff", Some(3), None, |_| true, |_| None).unwrap();
    assert!(matches!(rt.ecrire_reglage(None, &ordre), Err(Refus::Impossible(_))));
    assert!(matches!(rt.ecrire(None, "x", &[("x", &[1])]), Err(Refus::Impossible(_))));
    assert!(matches!(rt.ecrire(Some("m9"), "x", &[]), Err(Refus::MachineInconnue(_))));
    assert_eq!(libelles(&rt), [""; 0], "pas même la relecture");
    rt.demander_mode(None, 0).unwrap();
    assert!(rt.demander_mode(None, 3).is_err());
}
