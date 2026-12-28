//! Le point d'entrée MCP (Streamable HTTP, sans session) : `/mcp`.
//!
//! Le jeton est contrôlé à chaque requête, avant que le protocole n'en lise un octet : une
//! révocation vaut donc dès la suivante. Un outil hors de portée n'existe pas pour le client.

mod outils;

use std::sync::Arc;

use coffeelink_runtime::Runtime;
use coffeelink_store::Base;
use laravel::axum::body::Body;
use laravel::axum::extract::Request as RequeteHttp;
use laravel::http::{HeaderMap, IntoResponse, StatusCode, header};
use laravel::prelude::*;
use laravel::task;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData, Implementation, JsonObject,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{RoleServer, ServerHandler};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use self::outils::{OUTILS, Outil, Services};
use super::{erreur, maintenant};
use crate::jetons;
use crate::parc::Parc;

pub const CORPS: usize = 64 * 1024;

const CONSIGNES: &str = "Pilote une vraie machine à café De'Longhi du réseau local. Les outils d'action agissent sur \
    l'appareil ou écrivent des données : ne les appeler qu'à la demande de l'utilisateur, et ne jamais répéter une \
    préparation dont l'issue est inconnue ; lire d'abord get_status.";

pub async fn servir(
    runtime: Inject<Runtime>,
    base: Inject<Base>,
    parc: Inject<Parc>,
    requete: RequeteHttp,
) -> laravel::Result<Response> {
    let Some(jeton) = porteur(requete.headers()) else {
        return Ok(refuser("jeton d'accès manquant (en-tête Authorization: Bearer <jeton>)"));
    };
    let portees = {
        let base = base.clone();
        task::spawn_blocking(move || jetons::ouvrir(&base, &jeton, maintenant())).await??
    };
    let Some(portees) = portees else { return Ok(refuser("jeton d'accès invalide ou révoqué")) };

    let serveur = Serveur { portees: portees.into(), appels: executer(Services { runtime, base, parc }) };
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(CORPS)
        // `garde_navigateur` a déjà contrôlé l'hôte et l'origine, avec ALLOWED_HOSTS.
        .disable_allowed_hosts();
    let service =
        StreamableHttpService::new(move || Ok(serveur.clone()), Arc::new(NeverSessionManager::default()), config);
    Ok(Response::from_http(service.handle(requete).await.map(Body::new)))
}

fn porteur(entetes: &HeaderMap) -> Option<String> {
    let (schema, jeton) = entetes.get(header::AUTHORIZATION)?.to_str().ok()?.split_once(' ')?;
    (schema.eq_ignore_ascii_case("bearer") && !jeton.is_empty()).then(|| jeton.to_owned())
}

fn refuser(message: &str) -> Response {
    erreur(StatusCode::UNAUTHORIZED, message).into_response().with_header("www-authenticate", "Bearer")
}

struct Appel {
    outil: &'static Outil,
    arguments: JsonObject,
    reponse: oneshot::Sender<Result<Value, String>>,
}

/// Les outils tournent ici, et non dans la tâche du protocole : elle n'a pas le contexte de
/// l'application, et s'interrompt quand le client raccroche. Un appel commencé va à son terme.
fn executer(services: Services) -> mpsc::Sender<Appel> {
    let (appels, mut recus) = mpsc::channel::<Appel>(1);
    task::spawn(async move {
        while let Some(Appel { outil, arguments, reponse }) = recus.recv().await {
            let _ = reponse.send(outil.appeler(services.clone(), arguments).await);
        }
    });
    appels
}

#[derive(Clone)]
struct Serveur {
    portees: Arc<[String]>,
    appels: mpsc::Sender<Appel>,
}

impl Serveur {
    fn outils(&self) -> impl Iterator<Item = &'static Outil> {
        OUTILS.iter().filter(|o| self.portees.iter().any(|p| p == o.portee))
    }
}

impl ServerHandler for Serveur {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("delonghi-lan-server", env!("CARGO_PKG_VERSION")))
            .with_instructions(CONSIGNES)
    }

    async fn list_tools(
        &self,
        _page: Option<PaginatedRequestParams>,
        _contexte: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.outils().map(Outil::fiche).collect()))
    }

    fn get_tool(&self, nom: &str) -> Option<Tool> {
        self.outils().find(|o| o.nom == nom).map(Outil::fiche)
    }

    async fn call_tool(
        &self,
        demande: CallToolRequestParams,
        _contexte: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Some(outil) = self.outils().find(|o| o.nom == demande.name) else {
            let message = format!("outil « {} » inconnu, ou hors de la portée de ce jeton", demande.name);
            return Err(ErrorData::invalid_params(message, None));
        };
        let (reponse, attendue) = oneshot::channel();
        let appel = Appel { outil, arguments: demande.arguments.unwrap_or_default(), reponse };
        let interrompu = |_| ErrorData::internal_error("appel interrompu : vérifier l'état avant de recommencer", None);
        self.appels.send(appel).await.map_err(|_| interrompu(()))?;
        let resultat = match attendue.await.map_err(|_| interrompu(()))? {
            Ok(rendu) => CallToolResult::success(vec![ContentBlock::text(rendu.to_string())]),
            Err(refus) => CallToolResult::error(vec![ContentBlock::text(refus)]),
        };
        Ok(resultat.into())
    }
}
