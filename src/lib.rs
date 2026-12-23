pub mod codigo;
pub mod erro;
pub mod handlers;
pub mod mercadopago;
pub mod model;
pub mod storage;

use std::sync::Arc;

use axum::Router;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderValue, Uri};
use axum::routing::{get, post, put};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::mercadopago::{ClienteMercadoPago, ErroMercadoPago, NovaPreferencia, Pagamento, PreferenciaCriada};
use crate::storage::Repositorio;

pub const DEFAULT_ALLOWED_ORIGINS: &[&str] = &["http://localhost:3000", "http://localhost:3001"];
pub const DEFAULT_SITE_URL: &str = "https://jairmeme.com.br";
pub const DEFAULT_NOTIFICATION_URL: &str = "https://casamento-api.fly.dev/webhooks/mercadopago";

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
pub struct ConfigPagamento {
    pub webhook_secret: String,
    pub notification_url: String,
    pub site_url: String,
}

pub struct MercadoPagoIndisponivel;

#[async_trait::async_trait]
impl ClienteMercadoPago for MercadoPagoIndisponivel {
    async fn criar_preferencia(
        &self,
        _preferencia: &NovaPreferencia,
    ) -> Result<PreferenciaCriada, ErroMercadoPago> {
        Err(ErroMercadoPago::RespostaInvalida(
            "cliente Mercado Pago não configurado".to_string(),
        ))
    }

    async fn buscar_pagamento(&self, _payment_id: &str) -> Result<Pagamento, ErroMercadoPago> {
        Err(ErroMercadoPago::RespostaInvalida(
            "cliente Mercado Pago não configurado".to_string(),
        ))
    }
}

#[derive(Clone)]
pub struct AppState {
    pub storage: Arc<dyn Repositorio>,
    pub admin_token: String,
    pub mp: Arc<dyn ClienteMercadoPago>,
    pub config_pagamento: ConfigPagamento,
}

pub fn build_app(storage: Arc<dyn Repositorio>, admin_token: String) -> Router {
    let origens = DEFAULT_ALLOWED_ORIGINS
        .iter()
        .map(|origem| HeaderValue::from_static(origem))
        .collect();
    let mp = Arc::new(MercadoPagoIndisponivel);
    let config_pagamento = ConfigPagamento {
        webhook_secret: "segredo-de-teste".to_string(),
        notification_url: DEFAULT_NOTIFICATION_URL.to_string(),
        site_url: DEFAULT_SITE_URL.to_string(),
    };
    build_app_com_origens(storage, admin_token, mp, config_pagamento, origens)
}

pub fn build_app_com_origens(
    storage: Arc<dyn Repositorio>,
    admin_token: String,
    mp: Arc<dyn ClienteMercadoPago>,
    config_pagamento: ConfigPagamento,
    allowed_origins: Vec<HeaderValue>,
) -> Router {
    let state = AppState {
        storage,
        admin_token,
        mp,
        config_pagamento,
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
        .route("/contribuicoes", post(handlers::criar_contribuicao))
        .route(
            "/webhooks/mercadopago",
            post(handlers::webhook_mercadopago),
        )
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
