//! La clé LAN d'une machine, demandée au compte De'Longhi de son propriétaire.
//!
//! Quatre appels : Gigya `accounts.login` puis `accounts.getJWT` pour l'identité, Ayla
//! `token_sign_in` pour un jeton d'accès, et `dsns/<DSN>/lan.json` pour la clé. C'est le seul
//! endroit du serveur qui sort du réseau local, et seulement sur demande.
//!
//! ⚠️ Rien ici n'est journalisé ni conservé. Un message rendu ne contient jamais un secret : ceux des
//! services sont repris, sauf s'ils répètent ce qu'on leur a confié (voir [`Echec::service`]).

use std::sync::LazyLock;

use laravel::http::client::{Client, Error, PendingRequest, reqwest};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::config::cloud::ReglagesCloud;

static APPLICATION: LazyLock<Value> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "fichier compilé dans le programme, et relu par les tests")]
    serde_json::from_str(include_str!("cloud-app.json")).expect("cloud-app.json lisible")
});

pub struct Cloud {
    http: Client,
    gigya_cle: String,
    gigya_url: String,
    ayla_id: String,
    ayla_secret: String,
    comptes_url: String,
    appareils_url: String,
    renouvellement: String,
    /// `AYLA_TOKEN`.
    pub jeton_configure: Option<String>,
}

/// Pas de `Debug` : ils portent un mot de passe, qui ne survit pas à la requête.
pub struct Identifiants {
    email: String,
    mot_de_passe: String,
    jwt: String,
}

impl Identifiants {
    /// Un champ d'un autre type compte comme absent : le refus qui le citerait montrerait sa valeur.
    pub fn lire(corps: &Value) -> Self {
        let texte = |champ: &str| corps[champ].as_str().unwrap_or_default();
        Self {
            email: texte("email").trim().to_owned(),
            mot_de_passe: texte("password").to_owned(),
            jwt: texte("jwt").trim().to_owned(),
        }
    }

    pub fn complets(&self) -> bool {
        !self.jwt.is_empty() || !(self.email.is_empty() || self.mot_de_passe.is_empty())
    }

    pub fn absents(&self) -> bool {
        self.jwt.is_empty() && self.email.is_empty() && self.mot_de_passe.is_empty()
    }

    /// D'où viendra la clé, pour le journal.
    pub fn origine(&self) -> &'static str {
        if self.jwt.is_empty() { "compte De'Longhi" } else { "JWT fourni" }
    }
}

/// Pas de `Debug` : ce sont des secrets.
pub struct Jetons {
    pub acces: String,
    /// Ayla n'en rend pas toujours.
    pub renouvellement: Option<String>,
}

/// Pas de `Debug` : elle porte la clé LAN.
pub struct CleTrouvee {
    pub cle: String,
    pub id: u64,
    pub statut: Value,
    pub maintien: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Echec {
    /// Pas de réponse, ou aucune qui juge ce qu'on lui a confié : il vaut peut-être encore.
    Injoignable(String),
    /// Un refus explicite.
    Refuse(String),
}

impl std::fmt::Display for Echec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Injoignable(message) | Self::Refuse(message)) = self;
        f.write_str(message)
    }
}

impl Echec {
    /// Un refus et les mots du service, tus s'ils contiennent un des secrets envoyés.
    fn service(quoi: &str, mots: &str, secrets: &[&str]) -> Self {
        let bavard = secrets.iter().any(|s| !s.is_empty() && mots.contains(s));
        let mots = if bavard { "détail masqué, il contenait un secret" } else { mots };
        let mots: String = mots.chars().take(300).collect();
        Self::Refuse(if mots.is_empty() { quoi.to_owned() } else { format!("{quoi} : {mots}") })
    }
}

impl Cloud {
    pub fn new(reglages: ReglagesCloud) -> Self {
        let choisir = |valeur: Option<String>, defaut: &str| {
            let defaut = || APPLICATION.pointer(defaut).and_then(Value::as_str).unwrap_or_default().to_owned();
            valeur.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).unwrap_or_else(defaut)
        };
        let centre = choisir(reglages.gigya_centre, "/gigya/datacenter");
        let gigya_url = choisir(reglages.gigya_url, "");
        Self {
            // Une redirection emporterait le mot de passe vers une adresse que personne n'a choisie.
            http: Client::new()
                .timeout(20.seconds())
                .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none())),
            gigya_cle: choisir(reglages.gigya_cle, "/gigya/apiKey"),
            gigya_url: if gigya_url.is_empty() { format!("https://accounts.{centre}.gigya.com") } else { gigya_url },
            ayla_id: choisir(reglages.ayla_id, "/ayla/appId"),
            ayla_secret: choisir(reglages.ayla_secret, "/ayla/appSecret"),
            comptes_url: choisir(reglages.ayla_comptes_url, "/ayla/userServiceUrl"),
            appareils_url: choisir(reglages.ayla_appareils_url, "/ayla/deviceServiceUrl"),
            renouvellement: choisir(reglages.ayla_renouvellement, "/ayla/refreshPath"),
            jeton_configure: reglages.ayla_jeton.map(|j| j.trim().to_owned()).filter(|j| !j.is_empty()),
        }
    }

    /// Ouvre le compte et rend un jeton d'accès Ayla.
    ///
    /// # Errors
    ///
    /// Le refus d'un des services, avec ses mots, ou son silence.
    pub async fn connecter(&self, qui: &Identifiants) -> Result<Jetons, Echec> {
        let jwt = if qui.jwt.is_empty() { self.identite(qui).await? } else { qui.jwt.clone() };
        let corps = json!({ "token": jwt, "app_id": self.ayla_id, "app_secret": self.ayla_secret });
        let requete = self.http.post(format!("{}/api/v1/token_sign_in.json", self.comptes_url)).json(corps);
        self.jetons("token_sign_in", requete, &[&jwt, &self.ayla_secret, &qui.mot_de_passe]).await
    }

    /// Un nouveau jeton d'accès sans mot de passe, à partir de la session mémorisée.
    ///
    /// # Errors
    ///
    /// Comme [`Cloud::connecter`].
    pub async fn renouveler(&self, jeton: &str) -> Result<Jetons, Echec> {
        let requete = self
            .http
            .post(format!("{}{}", self.comptes_url, self.renouvellement))
            .json(json!({ "user": { "refresh_token": jeton } }));
        let jetons = self.jetons("refresh_token", requete, &[jeton]).await?;
        // Ayla fait tourner ce jeton ; sans remplaçant, l'ancien reste le bon.
        let renouvellement = jetons.renouvellement.or_else(|| Some(jeton.to_owned()));
        Ok(Jetons { renouvellement, ..jetons })
    }

    /// La clé LAN de l'appareil qui porte ce numéro de série.
    ///
    /// # Errors
    ///
    /// Comme [`Cloud::connecter`], ou si ce compte n'a pas cet appareil.
    pub async fn cle_lan(&self, acces: &str, dsn: &str) -> Result<CleTrouvee, Echec> {
        // Il entre dans une adresse : un réglage mal saisi ne doit pas en désigner une autre.
        if dsn.is_empty() || !dsn.bytes().all(|o| o.is_ascii_alphanumeric() || o == b'-') {
            return Err(Echec::Refuse("numéro de série invalide".into()));
        }
        let requete = self
            .http
            .get(format!("{}/apiv1/dsns/{dsn}/lan.json", self.appareils_url))
            .header("authorization", format!("auth_token {acces}"));
        let (statut, corps) = lire("lan.json", requete).await?;
        let lan = &corps["lanip"];
        let cle = lan["lanip_key"].as_str().filter(|c| !c.is_empty());
        let id = &lan["lanip_key_id"];
        let id = id.as_u64().or_else(|| id.as_str()?.parse().ok()).filter(|&id| id > 0);
        match (cle, id) {
            (Some(cle), Some(id)) => Ok(CleTrouvee {
                cle: cle.to_owned(),
                id,
                statut: lan["status"].clone(),
                maintien: lan["keep_alive"].clone(),
            }),
            _ => Err(Echec::Refuse(format!("lan.json : réponse inattendue (HTTP {statut})"))),
        }
    }

    async fn identite(&self, qui: &Identifiants) -> Result<String, Echec> {
        // Pas de `targetEnv=mobile` : sa session signe des requêtes, elle ne s'échange pas.
        let session =
            self.gigya("accounts.login", &[("loginID", &qui.email), ("password", &qui.mot_de_passe)], qui).await?;
        let session = session["sessionInfo"]["cookieValue"].as_str().unwrap_or_default();
        if session.is_empty() {
            return Err(Echec::Refuse("accounts.login : pas de session dans la réponse".into()));
        }
        let identite = self.gigya("accounts.getJWT", &[("login_token", session)], qui).await?;
        match identite["id_token"].as_str() {
            Some(jwt) if !jwt.is_empty() => Ok(jwt.to_owned()),
            _ => Err(Echec::Refuse("accounts.getJWT : aucun id_token dans la réponse".into())),
        }
    }

    /// Gigya répond toujours 200 : c'est `errorCode` qui porte le verdict.
    async fn gigya(&self, methode: &str, champs: &[(&str, &str)], qui: &Identifiants) -> Result<Value, Echec> {
        let communs = [("apiKey", self.gigya_cle.as_str()), ("format", "json")];
        let formulaire: Vec<_> = communs.iter().chain(champs).collect();
        let requete = self.http.post(format!("{}/{methode}", self.gigya_url)).form(formulaire);
        let (_, corps) = lire(methode, requete).await?;
        let code = &corps["errorCode"];
        if code.is_null() || *code == 0 {
            return Ok(corps);
        }
        let [message, detail] = ["errorMessage", "errorDetails"].map(|c| corps[c].as_str().unwrap_or_default());
        let detail = if detail.is_empty() { String::new() } else { format!(" — {detail}") };
        let mut secrets = vec![qui.mot_de_passe.as_str()];
        secrets.extend(champs.iter().filter(|(nom, _)| *nom != "loginID").map(|(_, valeur)| *valeur));
        Err(Echec::service(methode, &format!("{message} [{code}]{detail}"), &secrets))
    }

    async fn jetons(&self, quoi: &str, requete: PendingRequest, secrets: &[&str]) -> Result<Jetons, Echec> {
        let (statut, corps) = lire(quoi, requete).await?;
        let texte = |champ: &str| corps[champ].as_str().filter(|t| !t.is_empty()).map(str::to_owned);
        match texte("access_token") {
            Some(acces) => Ok(Jetons { acces, renouvellement: texte("refresh_token") }),
            None => {
                let mots = texte("error").unwrap_or_default();
                let echec = Echec::service(quoi, format!("HTTP {statut} {mots}").trim_end(), secrets);
                Err(if matches!(statut, 400 | 401 | 403) { echec } else { Echec::Injoignable(echec.to_string()) })
            }
        }
    }
}

async fn lire(quoi: &str, requete: PendingRequest) -> Result<(u16, Value), Echec> {
    // L'erreur d'origine peut citer l'adresse ou le début d'une réponse : seul son genre est rendu.
    let reponse = requete.await.map_err(|erreur| {
        let motif = match erreur {
            Error::Connection(e) if e.is_timeout() => "pas de réponse à temps",
            _ => "service injoignable",
        };
        Echec::Injoignable(format!("{quoi} : {motif}"))
    })?;
    let statut = reponse.status().as_u16();
    let corps =
        reponse.json().map_err(|_| Echec::Injoignable(format!("{quoi} : réponse illisible (HTTP {statut})")))?;
    Ok((statut, corps))
}

#[cfg(test)]
mod tests {
    use super::{APPLICATION, Echec};

    #[test]
    fn les_constantes_de_l_application_sont_completes() {
        for chemin in ["/gigya/apiKey", "/gigya/datacenter", "/ayla/appId", "/ayla/appSecret", "/ayla/userServiceUrl"] {
            assert!(APPLICATION.pointer(chemin).and_then(|v| v.as_str()).is_some_and(|v| !v.is_empty()), "{chemin}");
        }
    }

    #[test]
    fn un_service_bavard_ne_fait_pas_fuir_un_secret() {
        let clair = Echec::service("login", "invalid loginID [403042]", &["s3cret", ""]);
        assert_eq!(clair.to_string(), "login : invalid loginID [403042]");
        assert!(!Echec::service("login", "bad password s3cret", &["s3cret"]).to_string().contains("s3cret"));
    }
}
