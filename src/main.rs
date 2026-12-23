use std::sync::Arc;

use axum::http::HeaderValue;
use casamento_api::mercadopago::MercadoPagoHttp;
use casamento_api::storage::PostgresStorage;
use casamento_api::{
    ConfigPagamento, DEFAULT_ALLOWED_ORIGINS, DEFAULT_NOTIFICATION_URL, DEFAULT_SITE_URL,
    build_app_com_origens, parse_allowed_origins,
};

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("falha ao instalar handler de Ctrl+C");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("falha ao instalar handler de SIGTERM")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("sinal de encerramento recebido, finalizando servidor...");
}

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "casamento_api=info,tower_http=info".into()),
        )
        .init();

    let admin_token = std::env::var("ADMIN_TOKEN").unwrap_or_else(|_| {
        eprintln!("ERRO: defina a variável de ambiente ADMIN_TOKEN (veja .env.example)");
        std::process::exit(1);
    });
    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        eprintln!("ERRO: defina a variável de ambiente DATABASE_URL (veja .env.example)");
        std::process::exit(1);
    });
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());

    let allowed_origins = match std::env::var("ALLOWED_ORIGINS") {
        Ok(raw) => parse_allowed_origins(&raw).unwrap_or_else(|e| {
            eprintln!("ERRO: {e}");
            std::process::exit(1);
        }),
        Err(std::env::VarError::NotPresent) => DEFAULT_ALLOWED_ORIGINS
            .iter()
            .map(|origem| HeaderValue::from_static(origem))
            .collect(),
        Err(e) => {
            eprintln!("ERRO ao ler ALLOWED_ORIGINS: {e}");
            std::process::exit(1);
        }
    };

    let storage = PostgresStorage::conectar(&database_url)
        .await
        .unwrap_or_else(|e| {
            eprintln!("ERRO ao conectar ao banco de dados Postgres/Supabase: {e}");
            std::process::exit(1);
        });

    let mp_access_token = std::env::var("MP_ACCESS_TOKEN").unwrap_or_else(|_| {
        eprintln!("ERRO: defina a variável de ambiente MP_ACCESS_TOKEN (veja .env.example)");
        std::process::exit(1);
    });
    let mp_webhook_secret = std::env::var("MP_WEBHOOK_SECRET").unwrap_or_else(|_| {
        eprintln!("ERRO: defina a variável de ambiente MP_WEBHOOK_SECRET (veja .env.example)");
        std::process::exit(1);
    });
    let site_url = std::env::var("SITE_URL").unwrap_or_else(|_| DEFAULT_SITE_URL.to_string());
    let notification_url =
        std::env::var("MP_NOTIFICATION_URL").unwrap_or_else(|_| DEFAULT_NOTIFICATION_URL.to_string());

    let mp = MercadoPagoHttp::novo(mp_access_token);
    let config_pagamento = ConfigPagamento {
        webhook_secret: mp_webhook_secret,
        notification_url,
        site_url,
    };

    let origens_log: Vec<&str> = allowed_origins
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    tracing::info!(origens = ?origens_log, "origens CORS carregadas");

    let app = build_app_com_origens(
        Arc::new(storage.clone()),
        admin_token,
        Arc::new(mp),
        config_pagamento,
        allowed_origins,
    );
    let endereco = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&endereco)
        .await
        .unwrap_or_else(|e| {
            eprintln!("ERRO ao subir servidor em {endereco}: {e}");
            std::process::exit(1);
        });

    tracing::info!("servidor ouvindo em http://{endereco}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("servidor falhou");

    storage.fechar().await;
}
