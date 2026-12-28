//! Ce que nous disons à la machine : `local_reg`, et la lecture de son DSN.

use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Bytes;
use hyper::header::{CONNECTION, CONTENT_TYPE, HOST};
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::{MissedTickBehavior, interval, timeout};

use crate::machine::Machine;
use crate::{Runtime, Sens};

const PERIODE: Duration = Duration::from_millis(2500);
const REPONSE_MAX: usize = 64 * 1024;

type Erreur = Box<dyn std::error::Error + Send + Sync>;

/// S'annonce tant que l'écoute est active. Une seule boucle tourne à la fois par machine.
pub(crate) async fn boucle(rt: Runtime, machine: Arc<Machine>) {
    machine.modifier(|e| e.noter(Sens::Systeme, "écoute", "démarrée"));
    if machine.etat().dsn.is_none() {
        lire_dsn(&machine).await;
    }
    let mut battement = interval(PERIODE);
    // Après une annonce lente, ne pas rattraper les tours manqués en rafale.
    battement.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        battement.tick().await;
        let finie = machine.modifier(|e| {
            let finie = !e.ecoute_active();
            if finie {
                e.ecoute_jusqua = None;
                e.annonce_en_cours = false;
                e.noter(Sens::Systeme, "écoute", "terminée");
            }
            finie
        });
        if finie {
            return;
        }
        annoncer(&rt, &machine).await;
    }
}

async fn annoncer(rt: &Runtime, machine: &Machine) {
    let port = rt.port().port;
    let corps = json!({ "local_reg": {
        "ip": rt.0.config.serveur_ip, "port": port, "uri": "/local_lan", "notify": 1,
    }});
    let resume = match requete(machine, Method::POST, "/local_reg.json", Some(corps.to_string()), 8).await {
        // La machine répond 202 ; l'absence d'erreur ne se journalise pas toutes les 2,5 s.
        Ok((statut, _)) if statut < 300 => return,
        Ok((statut, _)) => format!("refusé : HTTP {statut}"),
        Err(e) => format!("machine injoignable : {e}"),
    };
    machine.modifier(|e| e.noter(Sens::Sortant, "local_reg", resume));
}

async fn lire_dsn(machine: &Machine) {
    let resultat = requete(machine, Method::GET, "/regtoken.json", None, 4).await;
    let dsn = resultat.and_then(|(_, corps)| {
        let json: Value = serde_json::from_slice(&corps)?;
        json["host_symname"].as_str().map(str::to_owned).ok_or_else(|| "réponse sans host_symname".into())
    });
    machine.modifier(|e| match dsn {
        Ok(dsn) => {
            e.noter(Sens::Entrant, "DSN", "lu sur la machine");
            e.dsn = Some(dsn);
        }
        Err(erreur) => e.noter(Sens::Entrant, "DSN", format!("inconnu : {erreur}")),
    });
}

/// Une requête HTTP directe : ni proxy système, ni redirection, en-têtes dans la casse habituelle.
async fn requete(
    machine: &Machine,
    methode: Method,
    chemin: &str,
    corps: Option<String>,
    secondes: u64,
) -> Result<(u16, Bytes), Erreur> {
    let config = &machine.config;
    let hote = config.ip.as_deref().ok_or("adresse de la machine non configurée")?;
    timeout(Duration::from_secs(secondes), async {
        let flux = TcpStream::connect((hote, config.port)).await?;
        let adresse = flux.peer_addr()?.ip();
        machine.etat().adresse = Some(adresse);
        let (mut envoi, connexion) = hyper::client::conn::http1::Builder::new()
            .title_case_headers(true)
            .handshake::<_, Full<Bytes>>(TokioIo::new(flux))
            .await?;
        tokio::spawn(connexion);
        let mut requete = Request::builder().method(methode).uri(chemin).header(HOST, hote).header(CONNECTION, "close");
        if corps.is_some() {
            requete = requete.header(CONTENT_TYPE, "application/json");
        }
        let reponse = envoi.send_request(requete.body(Full::from(corps.unwrap_or_default()))?).await?;
        let statut = reponse.status().as_u16();
        let corps = Limited::new(reponse.into_body(), REPONSE_MAX).collect().await?.to_bytes();
        Ok((statut, corps))
    })
    .await
    .map_err(|_| "délai dépassé")?
}
