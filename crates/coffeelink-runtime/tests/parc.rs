//! La liste des machines change pendant que le serveur tourne : jamais au profit de la mauvaise.
#![allow(clippy::unwrap_used)]

use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::Duration;

use coffeelink_core::boisson::{Action, Reglage};
use coffeelink_core::session::{Echange, Enveloppe, Role, SessionLan};
use coffeelink_runtime::{Config, ConfigMachine, Generation, Refus, Runtime, VueMachine};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::time::timeout;

const CLE_1: &str = "Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=";
const CLE_2: &str = "dW5lLWF1dHJlLWNsZS1maWN0aXZl";
const CLE_3: &str = "dW5lLXRyb2lzaWVtZS1jbGU=";

fn lancer(machines: impl IntoIterator<Item = ConfigMachine>) -> Runtime {
    let serveur = Config { serveur_ip: Some("127.0.0.1".into()), port: 0, machine_source: None, commandes: true };
    Runtime::new(serveur, machines, &mpsc::channel().0)
}

/// `m1` en 127.0.0.1, `m2` en 127.0.0.2… Rien n'écoute à leur port : une annonce y échoue aussitôt.
fn machine(n: u8) -> ConfigMachine {
    ConfigMachine {
        id: format!("m{n}"),
        label: None,
        ip: Some(format!("127.0.0.{n}")),
        port: 1,
        dsn: Some(format!("AC000W0TEST{n}")),
        cle_lan: [CLE_1, CLE_2, CLE_3][usize::from(n) - 1].into(),
        cle_lan_id: Some(40 + u64::from(n)),
        generation: Generation::Classic,
    }
}

fn vue(rt: &Runtime, id: &str) -> VueMachine {
    rt.vue().machines.into_iter().find(|m| m.id == id).unwrap()
}

/// Un appareil simulé : une connexion depuis sa propre adresse, et sa session.
struct Appareil {
    flux: TcpStream,
    session: Option<SessionLan>,
}

impl Appareil {
    async fn connecter(n: u8, serveur: SocketAddr) -> Self {
        let prise = TcpSocket::new_v4().unwrap();
        prise.bind(format!("127.0.0.{n}:0").parse().unwrap()).unwrap();
        let flux = prise.connect(([127, 0, 0, 1], serveur.port()).into()).await.unwrap();
        Self { flux, session: None }
    }

    async fn appeler(&mut self, methode: &str, chemin: &str, corps: &str) -> (u16, String) {
        let taille = corps.len();
        let requete =
            format!("{methode} /local_lan/{chemin} HTTP/1.1\r\nHost: x\r\nContent-Length: {taille}\r\n\r\n{corps}");
        self.flux.write_all(requete.as_bytes()).await.unwrap();
        let mut recu = String::new();
        loop {
            let mut bloc = [0; 4096];
            let lus = timeout(Duration::from_secs(5), self.flux.read(&mut bloc)).await.unwrap().unwrap();
            assert_ne!(lus, 0, "connexion fermée");
            recu.push_str(std::str::from_utf8(&bloc[..lus]).unwrap());
            if let Some((tete, corps)) = recu.split_once("\r\n\r\n") {
                let taille = tete.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap();
                if corps.len() == taille.parse::<usize>().unwrap() {
                    return (tete[9..12].parse().unwrap(), corps.to_owned());
                }
            }
        }
    }

    /// Rend le statut : 200 si la session est ouverte.
    async fn ouvrir(&mut self, cle: &str, id: u64) -> u16 {
        let demande = json!({ "key_exchange": {
            "ver": 1, "proto": 1, "key_id": id, "random_1": "abcdefghijklmnop", "time_1": 123_456,
        }});
        let (statut, corps) = self.appeler("POST", "key_exchange.json", &demande.to_string()).await;
        if statut == 200 {
            let r: Value = serde_json::from_str(&corps).unwrap();
            let echange = Echange {
                cle_lan: cle.as_bytes(),
                random1: "abcdefghijklmnop",
                random2: r["random_2"].as_str().unwrap(),
                time1: "123456",
                time2: &r["time_2"].to_string(),
            };
            self.session = Some(SessionLan::new(&echange, Role::Device));
        }
        statut
    }

    /// Le nom de la propriété servie, ou le statut du refus.
    async fn visiter(&mut self) -> Result<Option<String>, u16> {
        let (statut, corps) = self.appeler("GET", "commands.json", "").await;
        if statut != 200 {
            return Err(statut);
        }
        let enveloppe: Enveloppe = serde_json::from_str(&corps).unwrap();
        let clair = self.session.as_mut().unwrap().decapsuler(&enveloppe).unwrap();
        let clair: Value = serde_json::from_str(&clair).unwrap();
        Ok(clair["data"]["properties"][0]["property"]["name"].as_str().map(str::to_owned))
    }
}

fn cafe(rt: &Runtime, id: &str) {
    rt.preparer(Some(id), "Espresso", 1, 1, Action::Preparer, &[Reglage { id: 1, value: 40 }]).unwrap();
}

#[tokio::test]
async fn ajouter_retirer_ou_renommer_laisse_les_autres_tranquilles() {
    let rt = lancer([machine(1), machine(2)]);
    let port = rt.demarrer().await.unwrap();
    let mut premiere = Appareil::connecter(1, port).await;
    assert_eq!(premiere.ouvrir(CLE_1, 41).await, 200);
    rt.ecouter(Some("m1")).unwrap();
    assert_eq!(premiere.visiter().await, Ok(Some("device_connected".into())));
    let avant = vue(&rt, "m1");

    // La seconde s'en va, une troisième arrive, la première change de nom et n'est plus par défaut.
    cafe(&rt, "m2");
    let renommee = ConfigMachine { label: Some("Cuisine".into()), ..machine(1) };
    rt.synchroniser([machine(3), renommee]);

    let apres = vue(&rt, "m1");
    assert_eq!((apres.label.as_deref(), apres.session_depuis), (Some("Cuisine"), avant.session_depuis));
    assert!(apres.ecoute_jusqua.is_some());
    // La même connexion et le même flux chiffré : rien n'a été rouvert.
    assert_eq!(premiere.visiter().await, Ok(Some("data_request".into())));
    assert_eq!(rt.identifiant(None).unwrap(), "m3");
    assert_eq!(rt.ecouter(Some("m2")), Err(Refus::MachineInconnue("m2".into())));

    let mut troisieme = Appareil::connecter(3, port).await;
    assert_eq!(troisieme.ouvrir(CLE_3, 43).await, 200, "une machine ajoutée est admise sans redémarrer");
}

#[tokio::test]
async fn une_machine_retiree_ne_recoit_plus_rien() {
    let rt = lancer([machine(1), machine(2)]);
    let port = rt.demarrer().await.unwrap();
    let mut seconde = Appareil::connecter(2, port).await;
    assert_eq!(seconde.ouvrir(CLE_2, 42).await, 200);
    cafe(&rt, "m2");
    assert!(rt.retirer("m2"));
    assert!(!rt.retirer("m2"));
    // Sa connexion est encore ouverte : ni le café, ni celui d'une autre, ne doit y passer.
    cafe(&rt, "m1");
    assert_eq!(seconde.visiter().await, Err(412));
    assert_eq!(seconde.ouvrir(CLE_2, 42).await, 412);
    assert_eq!(seconde.ouvrir(CLE_1, 41).await, 412);
    assert_eq!(vue(&rt, "m1").file.total, 1);
}

#[tokio::test]
async fn une_autre_adresse_annule_ce_qui_visait_l_ancienne() {
    let rt = lancer([machine(1)]);
    let port = rt.demarrer().await.unwrap();
    let mut ancienne = Appareil::connecter(1, port).await;
    assert_eq!(ancienne.ouvrir(CLE_1, 41).await, 200);
    cafe(&rt, "m1");

    // Le même appareil, ou un autre : le serveur ne peut pas le savoir.
    rt.synchroniser([ConfigMachine { ip: Some("127.0.0.3".into()), ..machine(1) }]);
    let apres = vue(&rt, "m1");
    assert_eq!((apres.file.total, apres.session_depuis, apres.ecoute_jusqua), (0, None, None));
    assert_eq!(apres.file.finies[0].motif.as_deref(), Some("adresse ou clé modifiée"));
    assert_eq!(ancienne.visiter().await, Err(412));

    let mut nouvelle = Appareil::connecter(3, port).await;
    assert_eq!(nouvelle.ouvrir(CLE_1, 41).await, 200);
    assert_eq!(nouvelle.visiter().await, Ok(None), "le café demandé avant ne la suit pas");
    cafe(&rt, "m1");
    assert_eq!(vue(&rt, "m1").file.encours.or_else(|| vue(&rt, "m1").file.attente.pop()).unwrap().id, "t2");
}

#[tokio::test]
async fn une_autre_cle_exige_une_nouvelle_session() {
    let rt = lancer([machine(1)]);
    let port = rt.demarrer().await.unwrap();
    let mut appareil = Appareil::connecter(1, port).await;
    assert_eq!(appareil.ouvrir(CLE_1, 41).await, 200);
    rt.synchroniser([ConfigMachine { cle_lan: CLE_2.into(), cle_lan_id: Some(42), ..machine(1) }]);
    assert_eq!(appareil.visiter().await, Err(412));
    assert_eq!(appareil.ouvrir(CLE_1, 41).await, 412, "l'ancienne clé ne vaut plus rien");
    assert_eq!(appareil.ouvrir(CLE_2, 42).await, 200);
}

#[tokio::test]
async fn la_generation_change_sans_couper_la_session() {
    let rt = lancer([machine(1)]);
    let port = rt.demarrer().await.unwrap();
    let mut appareil = Appareil::connecter(1, port).await;
    assert_eq!(appareil.ouvrir(CLE_1, 41).await, 200);
    rt.lire_statistiques(None, &[(100, 10)], false).unwrap();
    cafe(&rt, "m1");
    rt.synchroniser([ConfigMachine { generation: Generation::Striker, ..machine(1) }]);
    let file = vue(&rt, "m1").file;
    assert_eq!((file.total, file.finies[0].label.as_str()), (1, "Préparer Espresso"), "la lecture, elle, reste");
    appareil.visiter().await.unwrap();
    assert_eq!(appareil.visiter().await, Ok(Some("app_data_request".into())));
}

/// Répond une fois à une requête HTTP, avec ce corps.
async fn repondre_une_fois(ecouteur: TcpListener, corps: &'static str) -> String {
    let (mut flux, _) = ecouteur.accept().await.unwrap();
    let mut requete = vec![0; 2048];
    let lus = flux.read(&mut requete).await.unwrap();
    let reponse = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{corps}", corps.len());
    flux.write_all(reponse.as_bytes()).await.unwrap();
    String::from_utf8(requete[..lus].to_vec()).unwrap()
}

#[tokio::test]
async fn la_sonde_distingue_la_machine_d_un_autre_appareil() {
    for (corps, dsn) in [
        (r#"{"registered":1,"host_symname":"AC000W0TEST"}"#, Some("AC000W0TEST")),
        (r#"{"host_symname":"../../x"}"#, None),
        ("<html>", None),
    ] {
        let ecouteur = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = ecouteur.local_addr().unwrap().port();
        // Un nom, pas une adresse : la machine refuserait qu'on le lui répète dans `Host`.
        let rt = lancer([ConfigMachine { ip: Some("localhost".into()), port, ..machine(1) }]);
        let (sonde, requete) = tokio::join!(rt.sonder("m1"), repondre_une_fois(ecouteur, corps));
        let sonde = sonde.unwrap();
        assert_eq!((sonde.statut, sonde.dsn.as_deref()), (Some(200), dsn));
        assert!(requete.contains("Host: 127.0.0.1\r\n"), "{requete}");
    }
    let sonde = lancer([machine(1)]).sonder("m1").await.unwrap();
    assert!(sonde.statut.is_none() && sonde.erreur.is_some());
    assert!(lancer([]).sonder("m1").await.is_err());
}
