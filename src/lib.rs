pub mod codigo;
pub mod erro;
pub mod handlers;
pub mod model;
pub mod storage;

use std::sync::Arc;

use axum::Router;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderValue, Uri};
use axum::routing::{get, put};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::storage::RepositorioConvites;

pub const DEFAULT_ALLOWED_ORIGINS: &[&str] = &["http://localhost:3000", "http://localhost:3001"];

pub fn parse_allowed_origins(raw: &str) -> Result<Vec<HeaderValue>, String> {
    let mut origens = Vec::new();
    for item in raw.split(',') {
        let limpa = item.trim();
        if limpa.is_empty() {
            continue;
        }
        if limpa.ends_with('/') {
            return Err(format!(
                "origem inválida em ALLOWED_ORIGINS: '{limpa}' (remova a barra final)"
            ));
        }
        if limpa.contains('#') {
            return Err(format!(
                "origem inválida em ALLOWED_ORIGINS: '{limpa}' (não deve conter fragmento)"
            ));
        }
        if limpa.chars().any(|c| c.is_ascii_uppercase()) {
            return Err(format!(
                "origem inválida em ALLOWED_ORIGINS: '{limpa}' (use apenas minúsculas)"
            ));
        }
        let uri: Uri = limpa
            .parse()
            .map_err(|_| format!("origem inválida em ALLOWED_ORIGINS: '{limpa}'"))?;
        let scheme = match uri.scheme_str() {
            Some(s @ ("http" | "https")) => s,
            _ => {
                return Err(format!(
                    "origem inválida em ALLOWED_ORIGINS: '{limpa}' (use esquema http:// ou https://)"
                ));
            }
        };
        let Some(authority) = uri.authority() else {
            return Err(format!(
                "origem inválida em ALLOWED_ORIGINS: '{limpa}' (host ausente)"
            ));
        };
        if authority.as_str().contains('@') || authority.host().is_empty() {
            return Err(format!(
                "origem inválida em ALLOWED_ORIGINS: '{limpa}' (host inválido)"
            ));
        }
        if limpa != format!("{scheme}://{authority}") {
            return Err(format!(
                "origem inválida em ALLOWED_ORIGINS: '{limpa}' (não inclua caminho ou query string)"
            ));
        }
        let header_value = HeaderValue::from_str(limpa)
            .map_err(|_| format!("origem inválida em ALLOWED_ORIGINS: '{limpa}'"))?;
        origens.push(header_value);
    }
    if origens.is_empty() {
        return Err("ALLOWED_ORIGINS não contém nenhuma origem válida".to_string());
    }
    Ok(origens)
}

#[derive(Clone)]
pub struct AppState {
    pub storage: Arc<dyn RepositorioConvites>,
    pub admin_token: String,
}

pub fn build_app(storage: Arc<dyn RepositorioConvites>, admin_token: String) -> Router {
    let origens = DEFAULT_ALLOWED_ORIGINS
        .iter()
        .map(|origem| HeaderValue::from_static(origem))
        .collect();
    build_app_com_origens(storage, admin_token, origens)
}

pub fn build_app_com_origens(
    storage: Arc<dyn RepositorioConvites>,
    admin_token: String,
    allowed_origins: Vec<HeaderValue>,
) -> Router {
    let state = AppState {
        storage,
        admin_token,
    };

    let cors = CorsLayer::new()
        .allow_origin(allowed_origins)
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::PUT,
            axum::http::Method::DELETE,
            axum::http::Method::OPTIONS,
        ])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE]);

    Router::new()
        .route("/health", get(handlers::health))
        .route(
            "/convites",
            get(handlers::listar_convites).post(handlers::criar_convites),
        )
        .route(
            "/convites/{codigo}",
            get(handlers::obter_convite).delete(handlers::excluir_convite),
        )
        .route(
            "/convites/{codigo}/confirmacao",
            put(handlers::confirmar_presenca),
        )
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
