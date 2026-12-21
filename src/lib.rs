pub mod codigo;
pub mod erro;
pub mod handlers;
pub mod model;
pub mod storage;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, put};
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::storage::RepositorioConvites;

#[derive(Clone)]
pub struct AppState {
    pub storage: Arc<dyn RepositorioConvites>,
    pub admin_token: String,
}

pub fn build_app(storage: Arc<dyn RepositorioConvites>, admin_token: String) -> Router {
    let state = AppState {
        storage,
        admin_token,
    };

    let cors = CorsLayer::new()
        .allow_origin([
            "http://localhost:3000".parse().expect("origem válida"),
            "http://localhost:3001".parse().expect("origem válida"),
        ])
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::PUT,
            axum::http::Method::OPTIONS,
        ])
        .allow_headers(Any);

    Router::new()
        .route("/health", get(handlers::health))
        .route(
            "/convites",
            get(handlers::listar_convites).post(handlers::criar_convites),
        )
        .route("/convites/{codigo}", get(handlers::obter_convite))
        .route(
            "/convites/{codigo}/confirmacao",
            put(handlers::confirmar_presenca),
        )
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
