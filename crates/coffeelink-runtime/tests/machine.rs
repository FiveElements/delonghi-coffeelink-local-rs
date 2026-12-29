//! Une machine simulée face au vrai port d'écoute, sur la boucle locale.
#![allow(clippy::unwrap_used)]

use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::Duration;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD as STANDARD;
use coffeelink_core::boisson::{Action, Reglage, choisir_profil};
use coffeelink_core::session::{Echange, Enveloppe, Role, SessionLan};
use coffeelink_core::taches::VueTache;
use coffeelink_runtime::{
    Attente, Config, ConfigMachine, Contenu, Generation, Genre, Pas, Rang, Refus, Runtime, Tache, VueMachine,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::time::timeout;

const CLE: &str = "Y2xlLWZpY3RpdmUtcG91ci1sZXMtdGVzdHM=";
const CLE_2: &str = "dW5lLWF1dHJlLWNsZS1maWN0aXZl";
const REPOS: &str = "0BJ1DwIAAQgABwAAAAAAAADOZw==";

fn serveur() -> Config {
    Config { serveur_ip: Some("127.0.0.1".into()), port: 0, machine_source: None, commandes: false }
}

fn machine(adresse: Option<SocketAddr>) -> ConfigMachine {
    ConfigMachine {
        id: "m1".into(),
        label: None,
        ip: Some("127.0.0.1".into()),
        port: adresse.map_or(1, |a| a.port()),
        dsn: None,
        cle_lan: CLE.into(),
        cle_lan_id: Some(42),
        generation: Generation::Classic,
    }
}

/// Une seconde machine, avec sa propre clé.
fn seconde(ip: &str) -> ConfigMachine {
    ConfigMachine { id: "m2".into(), ip: Some(ip.into()), cle_lan: CLE_2.into(), cle_lan_id: Some(43), ..machine(None) }
}

/// Un runtime dont personne n'enregistre les lectures.
fn lancer(serveur: Config, machines: impl IntoIterator<Item = ConfigMachine>) -> Runtime {
    Runtime::new(serveur, machines, &mpsc::channel().0)
}

/// La tâche en cours, ou celle qui vient de finir : l'annonce peut l'avoir déjà conclue.
fn derniere(rt: &Runtime) -> VueTache {
    let file = seule(rt).file;
    file.encours.or_else(|| file.finies.into_iter().next()).unwrap()
}

fn seule(rt: &Runtime) -> VueMachine {
    rt.vue().machines.swap_remove(0)
}

/// Le port écoute sur toutes les interfaces : on le joint par la boucle locale.
async fn connecter(adresse: SocketAddr) -> TcpStream {
    TcpStream::connect(("127.0.0.1", adresse.port())).await.unwrap()
}

/// Lit un message HTTP : tête, puis exactement `Content-Length` octets.
async fn lire(flux: &mut TcpStream) -> (String, String) {
    let mut recu = Vec::new();
    loop {
        if let Some(fin) = recu.windows(4).position(|f| f == b"\r\n\r\n") {
            let tete = String::from_utf8(recu[..fin].to_vec()).unwrap();
            let taille = tete
                .lines()
                .find_map(|l| l.strip_prefix("Content-Length: "))
                .map_or(0, |n| n.parse::<usize>().unwrap());
            while recu.len() < fin + 4 + taille {
                assert_ne!(flux.read_buf(&mut recu).await.unwrap(), 0);
            }
            return (tete, String::from_utf8(recu[fin + 4..].to_vec()).unwrap());
        }
        assert_ne!(flux.read_buf(&mut recu).await.unwrap(), 0, "connexion fermée");
    }
}

async fn appeler(flux: &mut TcpStream, methode: &str, chemin: &str, corps: &str) -> (String, String) {
    let requete =
        format!("{methode} /local_lan/{chemin} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n{corps}", corps.len());
    flux.write_all(requete.as_bytes()).await.unwrap();
    timeout(Duration::from_secs(5), lire(flux)).await.unwrap()
}

fn echange(cle: u64) -> String {
    json!({ "key_exchange": { "ver": 1, "proto": 1, "key_id": cle, "random_1": "abcdefghijklmnop", "time_1": 123_456 } })
        .to_string()
}

async fn ouvrir_session(flux: &mut TcpStream) -> SessionLan {
    ouvrir_session_avec(flux, CLE, 42).await
}

async fn ouvrir_session_avec(flux: &mut TcpStream, cle: &str, id: u64) -> SessionLan {
    let (tete, corps) = appeler(flux, "POST", "key_exchange.json", &echange(id)).await;
    assert!(tete.starts_with("HTTP/1.1 200"), "{tete}");
    let r: Value = serde_json::from_str(&corps).unwrap();
    let echange = Echange {
        cle_lan: cle.as_bytes(),
        random1: "abcdefghijklmnop",
        random2: r["random_2"].as_str().unwrap(),
        time1: "123456",
        time2: &r["time_2"].to_string(),
    };
    SessionLan::new(&echange, Role::Device)
}

async fn visiter(flux: &mut TcpStream, session: &mut SessionLan) -> Value {
    let (_, corps) = appeler(flux, "GET", "commands.json", "").await;
    let enveloppe: Enveloppe = serde_json::from_str(&corps).unwrap();
    serde_json::from_str(&session.decapsuler(&enveloppe).unwrap()).unwrap()
}

#[tokio::test]
async fn une_session_complete_sur_une_seule_connexion() {
    // La machine simulée côté client : elle reçoit la lecture du DSN, puis l'annonce.
    let simulee = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let rt = lancer(serveur(), [machine(Some(simulee.local_addr().unwrap()))]);
    let adresse = rt.demarrer().await.unwrap();
    assert_eq!(rt.demarrer().await.unwrap(), adresse, "démarrer deux fois n'ouvre qu'un port");
    rt.ecouter(None).unwrap();

    let (mut flux, _) = simulee.accept().await.unwrap();
    let (tete, _) = lire(&mut flux).await;
    assert!(tete.starts_with("GET /regtoken.json "), "{tete}");
    let corps = r#"{"registered":1,"host_symname":"AC000W0TEST"}"#;
    flux.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{corps}", corps.len()).as_bytes())
        .await
        .unwrap();
    let (mut flux, _) = simulee.accept().await.unwrap();
    let (tete, corps) = lire(&mut flux).await;
    assert!(tete.starts_with("POST /local_reg.json "), "{tete}");
    let annonce: Value = serde_json::from_str(&corps).unwrap();
    let attendu = json!({ "ip": "127.0.0.1", "port": adresse.port(), "uri": "/local_lan", "notify": 1 });
    assert_eq!(annonce["local_reg"], attendu);

    let mut flux = connecter(adresse).await;
    let mut session = ouvrir_session(&mut flux).await;

    let presence = visiter(&mut flux, &mut session).await;
    assert_eq!(presence["data"]["properties"][0]["property"]["name"], "device_connected");
    let demande = visiter(&mut flux, &mut session).await;
    let p = &demande["data"]["properties"][0]["property"];
    assert_eq!((&p["name"], &p["dsn"]), (&json!("data_request"), &json!("AC000W0TEST")));
    assert!(p["value"].as_str().unwrap().starts_with("DQV1D"), "seule la demande de monitor est émise");

    let mut vues = rt.abonner();
    vues.mark_unchanged();
    let etat = json!({ "properties": [{ "property": { "name": "d302_monitor", "value": REPOS } }] });
    let (tete, accuse) =
        appeler(&mut flux, "POST", "property/datapoint.json", &session.encapsuler(&etat.to_string())).await;
    // L'accusé fait avancer le flux chiffré : la machine le déchiffre aussi.
    session.decapsuler(&serde_json::from_str(&accuse).unwrap()).unwrap();
    assert!(tete.contains("Content-Length: "), "{tete}");
    assert!(!tete.to_lowercase().contains("transfer-encoding"), "{tete}");
    assert!(!tete.to_lowercase().contains("connection: close"), "{tete}");
    assert!(vues.has_changed().unwrap());
    let vue = seule(&rt);
    assert_eq!(vue.monitor.unwrap().monitor.state_byte, 2);

    // L'écoute arrêtée, la machine repart les mains vides.
    rt.arreter_ecoute(None).unwrap();
    assert_eq!(visiter(&mut flux, &mut session).await["data"], json!({}));
}

#[tokio::test]
async fn les_requetes_hors_session_sont_refusees() {
    let rt = lancer(serveur(), [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    assert!(appeler(&mut flux, "GET", "commands.json", "").await.0.starts_with("HTTP/1.1 412"));
    assert!(appeler(&mut flux, "POST", "key_exchange.json", &echange(7)).await.0.starts_with("HTTP/1.1 412"));
    assert!(appeler(&mut flux, "POST", "key_exchange.json", "{").await.0.starts_with("HTTP/1.1 400"));

    let _session = ouvrir_session(&mut flux).await;
    let faux = json!({ "enc": "AAAAAAAAAAAAAAAAAAAAAA==", "sign": "AAAA" }).to_string();
    appeler(&mut flux, "POST", "property/datapoint.json", &faux).await;
    let vue = seule(&rt);
    assert!(vue.monitor.is_none());
    assert!(vue.journal[0].resume.contains("signature HMAC invalide"));
}

#[tokio::test]
async fn un_corps_trop_gros_coupe_la_connexion() {
    let rt = lancer(serveur(), [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let requete = "POST /local_lan/key_exchange.json HTTP/1.1\r\nHost: x\r\nContent-Length: 100000\r\n\r\n";
    flux.write_all(requete.as_bytes()).await.unwrap();
    assert!(lire(&mut flux).await.0.starts_with("HTTP/1.1 413"));
}

#[tokio::test]
async fn un_reglage_manquant_est_dit() {
    let sans_adresse = Config { serveur_ip: None, ..serveur() };
    for (serveur, machine, mot) in [
        (sans_adresse, machine(None), "COFFEELINK_SERVER_IP"),
        (serveur(), ConfigMachine { port: 80, ..machine(None) }, "elle-même"),
        (serveur(), ConfigMachine { ip: None, ..machine(None) }, "MACHINE_IP"),
        (serveur(), ConfigMachine { cle_lan: String::new(), ..machine(None) }, "clé LAN inconnue"),
        (serveur(), ConfigMachine { cle_lan_id: None, ..machine(None) }, "LANIP_KEY_ID"),
        (serveur(), machine(None), "pas encore ouvert"),
    ] {
        let rt = lancer(serveur, [machine]);
        assert!(rt.ecouter(None).unwrap_err().to_string().contains(mot));
        assert!(seule(&rt).ecoute_jusqua.is_none());
    }
}

/// Une connexion venue d'une autre adresse que la machine.
async fn connecter_depuis(source: &str, adresse: SocketAddr) -> TcpStream {
    let prise = TcpSocket::new_v4().unwrap();
    prise.bind(format!("{source}:0").parse().unwrap()).unwrap();
    prise.connect(format!("127.0.0.1:{}", adresse.port()).parse().unwrap()).await.unwrap()
}

/// Vrai si le serveur ferme la connexion sans répondre.
async fn est_ecartee(flux: &mut TcpStream) -> bool {
    let _ = flux.write_all(b"GET /local_lan/commands.json HTTP/1.1\r\nHost: x\r\n\r\n").await;
    timeout(Duration::from_secs(5), flux.read_u8()).await.expect("connexion laissée ouverte").is_err()
}

#[tokio::test]
async fn port_occupe_l_ecoute_est_refusee_puis_reprend() {
    let occupant = TcpListener::bind("0.0.0.0:0").await.unwrap();
    let port = occupant.local_addr().unwrap().port();
    let rt = lancer(Config { port, ..serveur() }, [machine(None)]);
    for _ in 0..2 {
        rt.demarrer().await.unwrap_err();
    }
    assert!(rt.ecouter(None).unwrap_err().to_string().contains(&format!("le port {port}")));
    let m = seule(&rt);
    assert!(m.probleme.unwrap().contains("déjà pris"));
    assert!(m.ecoute_jusqua.is_none(), "rien ne doit être annoncé");
    let journal = rt.vue().journal;
    assert_eq!((journal.len(), journal[0].repetitions), (1, 1), "la même cause n'est notée qu'une fois");

    drop(occupant);
    rt.demarrer().await.unwrap();
    assert_eq!(seule(&rt).probleme, None);
    rt.ecouter(None).unwrap();
}

#[tokio::test]
async fn un_tiers_ne_peut_ni_parler_ni_saturer_le_port() {
    let rt = lancer(serveur(), [machine(None)]);
    let adresse = rt.demarrer().await.unwrap();
    let mut flux = connecter(adresse).await;
    let mut session = ouvrir_session(&mut flux).await;

    let mut tiers = Vec::new();
    for _ in 0..40 {
        tiers.push(connecter_depuis("127.0.0.2", adresse).await);
    }
    assert!(est_ecartee(&mut tiers[0]).await);
    assert!(rt.vue().journal[0].resume.contains("127.0.0.2"));

    // La session n'a pas bougé, et la machine peut encore ouvrir une connexion.
    visiter(&mut flux, &mut session).await;
    ouvrir_session(&mut connecter(adresse).await).await;
}

fn derriere_un_nat() -> Config {
    Config { machine_source: Some("127.0.0.2".parse().unwrap()), ..serveur() }
}

#[tokio::test]
async fn une_adresse_de_nat_declaree_est_admise() {
    let rt = lancer(derriere_un_nat(), [machine(None)]);
    let adresse = rt.demarrer().await.unwrap();
    ouvrir_session(&mut connecter_depuis("127.0.0.2", adresse).await).await;
}

#[tokio::test]
async fn une_striker_recoit_et_envoie_ses_propres_proprietes() {
    let rt = lancer(serveur(), [ConfigMachine { generation: Generation::Striker, ..machine(None) }]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    rt.ecouter(None).unwrap();
    let mut session = ouvrir_session(&mut flux).await;
    visiter(&mut flux, &mut session).await;
    let demande = visiter(&mut flux, &mut session).await;
    assert_eq!(demande["data"]["properties"][0]["property"]["name"], "app_data_request");

    let etat = json!({ "properties": [{ "property": { "name": "d302_monitor_machine", "value": REPOS } }] });
    appeler(&mut flux, "POST", "property/datapoint.json", &session.encapsuler(&etat.to_string())).await;
    assert!(seule(&rt).monitor.is_some());
}

#[tokio::test]
async fn une_machine_qui_rouvre_une_session_a_chaque_visite_est_servie() {
    let rt = lancer(serveur(), [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    rt.lire_statistiques(None, &[(100, 10)], false).unwrap();
    let mut servies = Vec::new();
    // Relevé sur une ECAM réelle : une session par annonce, une seule visite par session.
    for _ in 0..2 {
        let mut session = ouvrir_session(&mut flux).await;
        let visite = visiter(&mut flux, &mut session).await;
        servies.push(visite["data"]["properties"][0]["property"]["name"].as_str().unwrap().to_owned());
    }
    assert_eq!(servies, ["device_connected", "data_request"]);
}

async fn pousser_etat(flux: &mut TcpStream, session: &mut SessionLan) {
    let etat = json!({ "properties": [{ "property": { "name": "d302_monitor", "value": REPOS } }] });
    pousser(flux, session, &etat.to_string()).await;
}

async fn pousser(flux: &mut TcpStream, session: &mut SessionLan, charge: &str) {
    let corps = session.encapsuler(charge);
    let (_, accuse) = appeler(flux, "POST", "property/datapoint.json", &corps).await;
    session.decapsuler(&serde_json::from_str(&accuse).unwrap()).unwrap();
}

#[tokio::test]
async fn deux_machines_gardent_des_sessions_distinctes() {
    let rt = lancer(serveur(), [machine(None), seconde("127.0.0.2")]);
    let adresse = rt.demarrer().await.unwrap();
    let (mut flux1, mut flux2) = (connecter(adresse).await, connecter_depuis("127.0.0.2", adresse).await);
    let mut s1 = ouvrir_session(&mut flux1).await;
    let mut s2 = ouvrir_session_avec(&mut flux2, CLE_2, 43).await;

    // Seule la seconde est écoutée ; les échanges s'entrelacent sans décaler l'autre flux chiffré.
    rt.ecouter(Some("m2")).unwrap();
    for _ in 0..3 {
        assert_eq!(visiter(&mut flux1, &mut s1).await["data"], json!({}));
        assert!(visiter(&mut flux2, &mut s2).await["data"]["properties"].is_array());
    }
    pousser_etat(&mut flux2, &mut s2).await;
    let vue = rt.vue();
    assert!(vue.machines[0].monitor.is_none() && vue.machines[0].ecoute_jusqua.is_none());
    assert!(vue.machines[1].monitor.is_some() && vue.machines[1].ecoute_jusqua.is_some());

    // La clé d'une machine ne vaut rien depuis l'adresse de l'autre.
    assert!(appeler(&mut flux1, "POST", "key_exchange.json", &echange(43)).await.0.starts_with("HTTP/1.1 412"));
    visiter(&mut flux1, &mut s1).await;
}

#[tokio::test]
async fn derriere_un_nat_l_echange_de_cles_designe_la_machine() {
    let rt = lancer(derriere_un_nat(), [machine(None), seconde("192.0.2.1")]);
    let adresse = rt.demarrer().await.unwrap();
    let mut flux1 = connecter_depuis("127.0.0.2", adresse).await;
    let mut flux2 = connecter_depuis("127.0.0.2", adresse).await;
    assert!(appeler(&mut flux1, "GET", "commands.json", "").await.0.starts_with("HTTP/1.1 412"), "laquelle ?");
    let mut s1 = ouvrir_session(&mut flux1).await;
    let mut s2 = ouvrir_session_avec(&mut flux2, CLE_2, 43).await;
    pousser_etat(&mut flux2, &mut s2).await;
    visiter(&mut flux1, &mut s1).await;
    let vue = rt.vue();
    assert!(vue.machines[0].monitor.is_none() && vue.machines[1].monitor.is_some());
}

#[tokio::test]
async fn deux_machines_de_meme_numero_de_cle_sont_refusees_derriere_un_nat() {
    let jumelle = ConfigMachine { cle_lan_id: Some(42), ..seconde("192.0.2.1") };
    let rt = lancer(derriere_un_nat(), [machine(None), jumelle]);
    let mut flux = connecter_depuis("127.0.0.2", rt.demarrer().await.unwrap()).await;
    assert!(appeler(&mut flux, "POST", "key_exchange.json", &echange(42)).await.0.starts_with("HTTP/1.1 412"));
}

#[tokio::test]
async fn une_machine_inconnue_n_est_jamais_remplacee_par_une_autre() {
    let rt = lancer(serveur(), [machine(None)]);
    rt.demarrer().await.unwrap();
    assert_eq!(rt.ecouter(Some("m9")), Err(Refus::MachineInconnue("m9".into())));
    assert_eq!(rt.arreter_ecoute(Some("m9")), Err(Refus::MachineInconnue("m9".into())));
    assert!(seule(&rt).ecoute_jusqua.is_none());
    assert!(lancer(serveur(), []).ecouter(None).is_err());
}

/// La seule réponse `0xA2` réelle connue : compteur 3000 = 9105.
const COMPTEUR: &str = "0AuiDwu4AAAjkS7A";

#[tokio::test]
async fn les_compteurs_se_lisent_au_rythme_de_la_machine() {
    let (depot, donnees) = mpsc::channel();
    let rt = Runtime::new(serveur(), [machine(None)], &depot);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;

    let plages = [(100, 10), (3000, 1)];
    let demande = rt.lire_statistiques(None, &plages, false).unwrap();
    assert_eq!((demande.id.as_str(), demande.position, demande.fusionnee), ("t1", 0, false));
    assert!(rt.lire_statistiques(None, &plages, false).unwrap().fusionnee, "deux clics, une seule lecture");
    assert!(seule(&rt).ecoute_jusqua.is_some(), "demander une lecture lance l'écoute");

    let reponse = json!({ "properties": [{ "property": { "name": "data_response", "value": COMPTEUR } }] }).to_string();
    let mut trames = Vec::new();
    for _ in 0..4 {
        let visite = visiter(&mut flux, &mut session).await;
        let p = &visite["data"]["properties"][0]["property"];
        if p["name"] != "data_request" {
            continue;
        }
        trames.push(p["value"].as_str().unwrap()[..8].to_owned());
        if trames.len() == 1 {
            // Un état poussé de lui-même ne doit pas passer pour la réponse aux compteurs.
            pousser_etat(&mut flux, &mut session).await;
            assert_eq!(derniere(&rt).faits, 0);
        }
        if trames.len() != 2 {
            pousser(&mut flux, &mut session, &reponse).await;
        }
    }
    // Octets 0 à 5 : commande 0xA2 puis identifiant ; la troisième visite n'a plus rien à demander.
    assert_eq!(trames, ["DQiiDwBk", "DQiiDwu4", "DQV1D9ol"]);
    assert_eq!(derniere(&rt).faits, 2);
    let recues: Vec<_> = donnees.try_iter().map(|d| (d.machine, d.contenu)).collect();
    assert_eq!(recues, vec![("m1".into(), Contenu::Statistiques(vec![(3000, 9105)])); 2]);
}

#[tokio::test]
async fn arreter_l_ecoute_abandonne_les_lectures_en_le_disant() {
    let rt = lancer(serveur(), [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;
    rt.lire_statistiques(None, &[(100, 10)], false).unwrap();
    rt.arreter_ecoute(None).unwrap();
    let file = seule(&rt).file;
    assert_eq!((file.total, file.finies[0].motif.as_deref()), (0, Some("écoute arrêtée")));
    assert_eq!(visiter(&mut flux, &mut session).await["data"], json!({}));
}

#[tokio::test]
async fn un_message_tronque_rend_sa_premiere_valeur() {
    let rt = lancer(serveur(), [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;
    // Le message déchiffré est bien formé, mais son champ `data` est un objet coupé côté machine.
    let coupe = format!(r#"{{"property":{{"name":"d302_monitor","value":"{REPOS}"}},"x":[1,"#);
    let corps = session.encapsuler(&coupe);
    appeler(&mut flux, "POST", "property/datapoint.json", &corps).await;
    assert!(seule(&rt).monitor.is_some());
}

#[tokio::test]
async fn un_enregistrement_se_compte_et_son_echec_se_dit() {
    let rt = lancer(serveur(), [machine(None)]);
    let temoin = rt.temoin();
    temoin("m1", Ok(()));
    temoin("m1", Err("disque plein".into()));
    let vue = seule(&rt);
    assert_eq!((vue.enregistrements, vue.journal.len(), vue.journal[0].sujet), (1, 1, "base"));
    drop(rt);
    temoin("m1", Err("le runtime a disparu".into()));
}

#[tokio::test]
async fn sans_autorisation_rien_n_agit_sur_la_machine() {
    let agir = || {
        let pas = Pas::new("Préparation", Attente::Fenetre { trame: "AAA=".into() }, 75_000);
        Tache::new("Café", Rang::Commande, Genre::Commande, vec![pas])
    };
    let rt = lancer(serveur(), [machine(None)]);
    rt.demarrer().await.unwrap();
    assert!(matches!(rt.demander(None, agir()), Err(Refus::Impossible(_))));
    let vue = seule(&rt);
    assert_eq!((vue.file.total, vue.ecoute_jusqua), (0, None), "un refus ne doit même pas s'annoncer");

    let rt = lancer(Config { commandes: true, ..serveur() }, [machine(None)]);
    rt.demarrer().await.unwrap();
    assert_eq!(rt.demander(None, agir()).unwrap().position, 0);
}

/// Les trames servies pendant quelques visites, sans leur horodatage.
async fn visites(flux: &mut TcpStream, session: &mut SessionLan, nombre: usize) -> Vec<Vec<u8>> {
    let mut trames = Vec::new();
    for _ in 0..nombre {
        let visite = visiter(flux, session).await;
        let p = &visite["data"]["properties"][0]["property"];
        if p["name"] == "data_request" {
            let octets = STANDARD.decode(p["value"].as_str().unwrap()).unwrap();
            trames.push(octets[..octets.len() - 4].to_vec());
        }
    }
    trames
}

#[tokio::test]
async fn une_preparation_part_une_fois_et_l_arret_passe_devant() {
    let rt = lancer(Config { commandes: true, ..serveur() }, [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;

    let cafe = rt.preparer(None, "Espresso", 1, 2, Action::Preparer, &[Reglage { id: 1, value: 40 }]).unwrap();
    let second = rt.preparer(None, "Espresso", 1, 2, Action::Preparer, &[Reglage { id: 1, value: 40 }]);
    assert!(second.unwrap_err().to_string().contains("déjà en cours"), "deux écrans ne font pas deux cafés");
    let servies = visites(&mut flux, &mut session, 9).await;
    assert_eq!(servies.iter().filter(|t| **t == cafe.trame).count(), 1);
    assert_eq!(derniere(&rt).preparation, Some(1));

    let arret = rt.arreter(None, 1, 2).unwrap();
    assert_eq!(arret.enfilee.position, 0);
    let servies = visites(&mut flux, &mut session, 9).await;
    let agissent: Vec<_> = servies.iter().filter(|t| t[2] == 0x83).collect();
    assert!(agissent.iter().all(|t| **t == arret.trame), "rien d'autre qu'un arrêt ne part");
    assert_eq!(agissent.len(), 3, "un arrêt perdu laisserait couler : il est redit, mais pas sans fin");
}

#[tokio::test]
async fn le_profil_n_est_retenu_que_quand_la_machine_l_a_recu() {
    let (depot, donnees) = mpsc::channel();
    let rt = Runtime::new(Config { commandes: true, ..serveur() }, [machine(None)], &depot);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;

    rt.choisir_profil(None, 3).unwrap();
    assert_eq!(donnees.try_iter().count(), 0, "demandé, mais la machine ne sait encore rien");
    visites(&mut flux, &mut session, 4).await;
    let recues: Vec<_> = donnees.try_iter().map(|d| d.contenu).collect();
    assert_eq!(recues, [Contenu::ProfilImpose(3)]);
}

#[tokio::test]
async fn une_recette_lue_est_deposee_et_une_trame_abimee_ne_l_est_pas() {
    let (depot, donnees) = mpsc::channel();
    let rt = Runtime::new(serveur(), [machine(None)], &depot);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;
    let propriete = |valeur: &str| {
        json!({ "properties": [{ "property": { "name": "d039_1_rec_espresso", "value": valeur } }] }).to_string()
    };

    rt.lire_proprietes(None, "Boissons", &["d039_1_rec_espresso".to_owned()]).unwrap();
    visites(&mut flux, &mut session, 2).await;
    let reference: Value = serde_json::from_str(include_str!("../../../fixtures/boissons.json")).unwrap();
    let cas = reference["proprietes"].as_array().unwrap();
    let valeur = |nom: &str| cas.iter().find(|c| c["nom"] == nom).unwrap()["valeur"].as_str().unwrap().to_owned();
    pousser(&mut flux, &mut session, &propriete(&valeur("valeurs"))).await;
    pousser(&mut flux, &mut session, &propriete(&valeur("corrompue"))).await;

    let recues: Vec<_> = donnees.try_iter().map(|d| d.contenu).collect();
    let [Contenu::Propriete { nom, lue }] = &recues[..] else { panic!("{recues:?}") };
    assert_eq!((nom.as_str(), lue.genre, &lue.data["profileId"]), ("d039_1_rec_espresso", "values", &json!(3)));
    assert_eq!(derniere(&rt).faits, 1);
}

#[tokio::test]
async fn un_arret_ne_cede_pas_sa_visite_a_la_presence() {
    let rt = lancer(Config { commandes: true, ..serveur() }, [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;
    rt.ecouter(None).unwrap();
    for _ in 0..5 {
        visiter(&mut flux, &mut session).await;
    }
    rt.arreter(None, 1, 1).unwrap();
    // La sixième visite aurait dû redire la présence.
    let mut noms = Vec::new();
    for _ in 0..2 {
        let visite = visiter(&mut flux, &mut session).await;
        noms.push(visite["data"]["properties"][0]["property"]["name"].as_str().unwrap().to_owned());
    }
    assert_eq!(noms, ["data_request", "device_connected"]);
}

#[tokio::test]
async fn l_allumage_redit_le_profil_actif_seulement_s_il_est_connu() {
    let rt = lancer(Config { commandes: true, ..serveur() }, [machine(None)]);
    let mut flux = connecter(rt.demarrer().await.unwrap()).await;
    let mut session = ouvrir_session(&mut flux).await;

    let allumage = rt.alimenter(None, true, Some(3)).unwrap();
    let servies = visites(&mut flux, &mut session, 5).await;
    assert_eq!(servies.iter().filter(|t| **t == allumage.trame).count(), 1);
    assert!(servies.contains(&choisir_profil(3).to_vec()), "{servies:?}");

    rt.annuler(None, None).unwrap();
    rt.alimenter(None, true, None).unwrap();
    let servies = visites(&mut flux, &mut session, 5).await;
    assert!(servies.iter().all(|t| t[2] != 0xa9), "{servies:?}");
}
