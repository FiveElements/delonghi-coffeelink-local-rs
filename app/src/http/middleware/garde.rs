use std::net::IpAddr;

use laravel::config::Section;
use laravel::http::{IntoResponse, Next, StatusCode, middleware};
use laravel::prelude::*;
use serde_json::json;

use crate::config::coffeelink::Coffeelink;

/// Refuse ce qu'une page web tierce pourrait faire envoyer à un navigateur.
///
/// L'interface n'a pas d'authentification. Un `Host` inconnu trahit un rebinding DNS, une
/// `Origin` étrangère ou un corps non JSON une requête forgée. Un en-tête absent passe : aucun
/// navigateur ne l'omet. C'est une protection anti-CSRF, **pas** un contrôle d'accès.
#[middleware]
pub async fn garde_navigateur(config: Section<Coffeelink>, request: Request, next: Next) -> Response {
    let lecture = matches!(request.method().as_str(), "GET" | "HEAD" | "OPTIONS");
    let hote = request.header("host");
    let refus = if hote.is_some_and(|h| !hote_autorise(h, &config.hotes)) {
        Some((StatusCode::FORBIDDEN, "hôte non autorisé : l'ajouter à ALLOWED_HOSTS, ou passer par l'adresse IP"))
    } else if lecture {
        None
    } else if request.header("origin").is_some_and(|o| !meme_hote(o, hote.unwrap_or_default())) {
        Some((StatusCode::FORBIDDEN, "origine refusée"))
    } else if a_un_corps(&request) && !est_json(request.header("content-type")) {
        Some((StatusCode::UNSUPPORTED_MEDIA_TYPE, "corps refusé : application/json attendu"))
    } else {
        None
    };
    match refus {
        Some((statut, erreur)) => (statut, Json(json!({ "error": erreur }))).into_response(),
        None => next.run(request).await,
    }
}

fn a_un_corps(request: &Request) -> bool {
    request.header("content-length").is_some_and(|n| n != "0") || request.header("transfer-encoding").is_some()
}

fn est_json(type_contenu: Option<&str>) -> bool {
    let essence = type_contenu.and_then(|t| t.split(';').next()).unwrap_or_default();
    essence.trim().eq_ignore_ascii_case("application/json")
}

fn hote_autorise(hote: &str, autorises: &[String]) -> bool {
    let nom = match hote.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => hote.split(':').next().unwrap_or_default(),
    };
    let nom = nom.trim_end_matches('.').to_ascii_lowercase();
    nom.parse::<IpAddr>().is_ok()
        || nom == "localhost"
        || nom.ends_with(".local")
        || autorises.iter().any(|a| !nom.is_empty() && a.trim().trim_end_matches('.').eq_ignore_ascii_case(&nom))
}

fn meme_hote(origine: &str, hote: &str) -> bool {
    let sans_port = |h: &str, port: &str| h.strip_suffix(port).unwrap_or(h).to_ascii_lowercase();
    match origine.split_once("://") {
        Some(("http", o)) => sans_port(o, ":80") == sans_port(hote, ":80"),
        Some(("https", o)) => sans_port(o, ":443") == sans_port(hote, ":443"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{hote_autorise, meme_hote};

    #[test]
    fn hotes() {
        let liste = ["cafe.maison.lan".to_owned(), String::new()];
        for ok in ["192.168.1.2:8000", "[::1]:8000", "localhost", "cafe.local:8000", "CAFE.maison.lan.:80"] {
            assert!(hote_autorise(ok, &liste), "{ok}");
        }
        for non in ["pirate.example", "localhost.pirate.example", "cafe.maison.lan.pirate.example", ""] {
            assert!(!hote_autorise(non, &liste), "{non}");
        }
    }

    #[test]
    fn origines() {
        assert!(meme_hote("http://localhost:8000", "localhost:8000"));
        assert!(meme_hote("http://cafe.local", "cafe.local:80"));
        for non in ["null", "http://localhost:3000", "http://pirate.example", "file://localhost:8000"] {
            assert!(!meme_hote(non, "localhost:8000"), "{non}");
        }
    }
}
