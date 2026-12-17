use casamento_api::build_app;
use casamento_api::storage::Storage;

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
    let database_path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "casamento.redb".into());
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());

    let storage = Storage::abrir(&database_path).unwrap_or_else(|e| {
        eprintln!("ERRO ao abrir banco de dados em '{database_path}': {e}");
        std::process::exit(1);
    });

    let app = build_app(storage, admin_token);
    let endereco = format!("0.0.0.0:{port}");
    let listener = tokio::net::TcpListener::bind(&endereco)
        .await
        .unwrap_or_else(|e| {
            eprintln!("ERRO ao subir servidor em {endereco}: {e}");
            std::process::exit(1);
        });

    tracing::info!("servidor ouvindo em http://localhost:{port}");
    axum::serve(listener, app).await.expect("servidor falhou");
}
