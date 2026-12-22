use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use casamento_api::storage::MemoryStorage;
use casamento_api::{build_app, build_app_com_origens, parse_allowed_origins};
use serde_json::{Value, json};
use tower::ServiceExt;

const TOKEN: &str = "token-de-teste";

fn app_de_teste() -> axum::Router {
    let storage = Arc::new(MemoryStorage::new());
    build_app(storage, TOKEN.to_string())
}

async fn corpo_json(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn req_admin(method: &str, uri: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {TOKEN}"));
    match body {
        Some(json_body) => builder
            .header("content-type", "application/json")
            .body(Body::from(json_body.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

const CAMPOS_PESSOAIS: [&str; 4] = ["whatsapp", "email", "restricao_alimentar", "mensagem"];

fn req_confirmacao(codigo: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("PUT")
        .uri(format!("/convites/{codigo}/confirmacao"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn assert_sem_campos_pessoais(corpo: &Value) {
    for campo in CAMPOS_PESSOAIS {
        assert!(
            corpo.get(campo).is_none(),
            "resposta pública não deve conter '{campo}'"
        );
    }
}

async fn convite_no_admin(app: &axum::Router, codigo: &str) -> Value {
    let response = app
        .clone()
        .oneshot(req_admin("GET", "/convites", None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    corpo
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["codigo"] == codigo)
        .unwrap()
        .clone()
}

async fn criar_convite(app: &axum::Router, nome: &str) -> Value {
    let response = app
        .clone()
        .oneshot(req_admin(
            "POST",
            "/convites",
            Some(json!([{ "nome": nome }])),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    corpo[0].clone()
}

#[tokio::test]
async fn criar_convites_sem_token_retorna_401() {
    let app = app_de_teste();
    let request = Request::builder()
        .method("POST")
        .uri("/convites")
        .header("content-type", "application/json")
        .body(Body::from(json!([{ "nome": "Maria" }]).to_string()))
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn criar_convites_retorna_codigos_unicos() {
    let app = app_de_teste();
    let response = app
        .clone()
        .oneshot(req_admin(
            "POST",
            "/convites",
            Some(json!([{ "nome": "Maria Silva" }, { "nome": "João Santos" }])),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    let convites = corpo.as_array().unwrap();
    assert_eq!(convites.len(), 2);
    assert_eq!(convites[0]["nome"], "Maria Silva");
    assert_eq!(convites[0]["status"], "pendente");
    assert_eq!(convites[0]["codigo"].as_str().unwrap().len(), 8);
    assert_ne!(convites[0]["codigo"], convites[1]["codigo"]);
}

#[tokio::test]
async fn criar_convites_lista_vazia_retorna_400() {
    let app = app_de_teste();
    let response = app
        .oneshot(req_admin("POST", "/convites", Some(json!([]))))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn criar_convites_com_nome_invalido_no_lote_nao_grava_nenhum() {
    let app = app_de_teste();
    let response = app
        .clone()
        .oneshot(req_admin(
            "POST",
            "/convites",
            Some(json!([{ "nome": "Maria Silva" }, { "nome": "   " }])),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let lista = app
        .oneshot(req_admin("GET", "/convites", None))
        .await
        .unwrap();
    assert_eq!(lista.status(), StatusCode::OK);
    let corpo = corpo_json(lista).await;
    assert_eq!(corpo.as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn convidado_consulta_proprio_convite() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "Maria Silva").await;
    let codigo = convite["codigo"].as_str().unwrap();

    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("/convites/{codigo}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    assert_eq!(corpo["nome"], "Maria Silva");
    assert_eq!(corpo["status"], "pendente");
}

#[tokio::test]
async fn convite_inexistente_retorna_404() {
    let app = app_de_teste();
    let response = app
        .oneshot(
            Request::builder()
                .uri("/convites/NAOEXISTE")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn convidado_confirma_presenca_com_dados() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "Maria Silva").await;
    let codigo = convite["codigo"].as_str().unwrap();

    let confirmacao = json!({
        "confirmado": true,
        "whatsapp": "11999998888",
        "email": "maria@exemplo.com",
        "restricao_alimentar": "vegetariana",
        "mensagem": "Mal posso esperar!"
    });
    let response = app
        .clone()
        .oneshot(req_confirmacao(codigo, confirmacao))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    assert_eq!(corpo["status"], "confirmado");
    assert_sem_campos_pessoais(&corpo);

    let admin = convite_no_admin(&app, codigo).await;
    assert_eq!(admin["whatsapp"], "11999998888");
    assert_eq!(admin["email"], "maria@exemplo.com");
    assert_eq!(admin["restricao_alimentar"], "vegetariana");
    assert_eq!(admin["mensagem"], "Mal posso esperar!");
}

#[tokio::test]
async fn consulta_publica_nao_expoe_campos_pessoais() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "Maria Silva").await;
    let codigo = convite["codigo"].as_str().unwrap();

    app.clone()
        .oneshot(req_confirmacao(
            codigo,
            json!({
                "confirmado": true,
                "whatsapp": "11999998888",
                "email": "maria@exemplo.com",
                "restricao_alimentar": "vegetariana",
                "mensagem": "Mal posso esperar!"
            }),
        ))
        .await
        .unwrap();

    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("/convites/{codigo}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    assert_eq!(corpo["nome"], "Maria Silva");
    assert_eq!(corpo["status"], "confirmado");
    assert_sem_campos_pessoais(&corpo);
}

#[tokio::test]
async fn confirmacao_apenas_com_status_preserva_dados_salvos() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "Maria Silva").await;
    let codigo = convite["codigo"].as_str().unwrap();

    app.clone()
        .oneshot(req_confirmacao(
            codigo,
            json!({
                "confirmado": false,
                "whatsapp": "11999998888",
                "email": "maria@exemplo.com",
                "restricao_alimentar": "vegetariana",
                "mensagem": "Mal posso esperar!"
            }),
        ))
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(req_confirmacao(codigo, json!({ "confirmado": true })))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    assert_eq!(corpo["status"], "confirmado");
    assert_sem_campos_pessoais(&corpo);

    let admin = convite_no_admin(&app, codigo).await;
    assert_eq!(admin["status"], "confirmado");
    assert_eq!(admin["whatsapp"], "11999998888");
    assert_eq!(admin["email"], "maria@exemplo.com");
    assert_eq!(admin["restricao_alimentar"], "vegetariana");
    assert_eq!(admin["mensagem"], "Mal posso esperar!");
}

#[tokio::test]
async fn convidado_recusa_presenca() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "João Santos").await;
    let codigo = convite["codigo"].as_str().unwrap();

    let response = app
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/convites/{codigo}/confirmacao"))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "confirmado": false }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    assert_eq!(corpo["status"], "recusado");
}

#[tokio::test]
async fn confirmacao_pode_ser_reeditada() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "Maria Silva").await;
    let codigo = convite["codigo"].as_str().unwrap();

    for confirmado in [true, false] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/convites/{codigo}/confirmacao"))
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "confirmado": confirmado }).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("/convites/{codigo}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let corpo = corpo_json(response).await;
    assert_eq!(corpo["status"], "recusado");
}

#[tokio::test]
async fn admin_lista_todos_os_convites() {
    let app = app_de_teste();
    criar_convite(&app, "Maria Silva").await;
    criar_convite(&app, "João Santos").await;

    let response = app
        .clone()
        .oneshot(req_admin("GET", "/convites", None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    assert_eq!(corpo.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn listar_convites_sem_token_retorna_401() {
    let app = app_de_teste();
    let response = app
        .oneshot(
            Request::builder()
                .uri("/convites")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn campos_vazios_ou_nulos_limpam_dados_salvos() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "Maria Silva").await;
    let codigo = convite["codigo"].as_str().unwrap();

    app.clone()
        .oneshot(req_confirmacao(
            codigo,
            json!({
                "confirmado": true,
                "whatsapp": "11999998888",
                "email": "maria@exemplo.com",
                "restricao_alimentar": "vegetariana",
                "mensagem": "Mal posso esperar!"
            }),
        ))
        .await
        .unwrap();

    let response = app
        .clone()
        .oneshot(req_confirmacao(
            codigo,
            json!({
                "confirmado": true,
                "whatsapp": "   ",
                "mensagem": "",
                "email": null
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let corpo = corpo_json(response).await;
    assert_sem_campos_pessoais(&corpo);

    let admin = convite_no_admin(&app, codigo).await;
    assert!(admin.get("whatsapp").is_none());
    assert!(admin.get("mensagem").is_none());
    assert!(admin.get("email").is_none());
    assert_eq!(admin["restricao_alimentar"], "vegetariana");
}

#[tokio::test]
async fn admin_continua_recebendo_campos_pessoais_na_listagem() {
    let app = app_de_teste();
    let convite = criar_convite(&app, "Maria Silva").await;
    let codigo = convite["codigo"].as_str().unwrap();

    app.clone()
        .oneshot(req_confirmacao(
            codigo,
            json!({ "confirmado": true, "whatsapp": "11999998888" }),
        ))
        .await
        .unwrap();

    let admin = convite_no_admin(&app, codigo).await;
    assert_eq!(admin["whatsapp"], "11999998888");
}

#[test]
fn parse_allowed_origins_aceita_lista_e_ignora_espacos() {
    let origens = parse_allowed_origins(
        " https://jairmeme.com.br , , https://www.jairmeme.com.br , http://localhost:3000 ",
    )
    .unwrap();
    assert_eq!(origens.len(), 3);
    assert_eq!(origens[0], "https://jairmeme.com.br");
    assert_eq!(origens[1], "https://www.jairmeme.com.br");
    assert_eq!(origens[2], "http://localhost:3000");
}

#[test]
fn parse_allowed_origins_rejeita_valores_invalidos() {
    for invalida in [
        "",
        "   ,  ",
        "*",
        "https://jairmeme.com.br/",
        "jairmeme.com.br",
        "ftp://jairmeme.com.br",
        "https://",
        "https://user@jairmeme.com.br",
        "https://jairmeme.com.br/rsvp",
        "https://jairmeme.com.br?a=1",
        "https://jairmeme.com.br#topo",
        "https://JAIRMEME.COM.BR",
    ] {
        assert!(
            parse_allowed_origins(invalida).is_err(),
            "deveria rejeitar '{invalida}'"
        );
    }
}

#[tokio::test]
async fn cors_padrao_libera_localhost_e_bloqueia_outras_origens() {
    let app = app_de_teste();

    for origem in ["http://localhost:3000", "http://localhost:3001"] {
        let resposta = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .header("origin", origem)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resposta.status(), StatusCode::OK);
        assert_eq!(
            resposta.headers().get("access-control-allow-origin").unwrap(),
            origem
        );
    }

    let bloqueado = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .header("origin", "https://jairmeme.com.br")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        bloqueado
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );
}

#[tokio::test]
async fn cors_permite_origens_configuradas_e_autoriza_headers_explicitos() {
    let storage = Arc::new(MemoryStorage::new());
    let origens =
        parse_allowed_origins("https://jairmeme.com.br,https://www.jairmeme.com.br").unwrap();
    let app = build_app_com_origens(storage, TOKEN.to_string(), origens);

    let preflight_admin = app
        .clone()
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/convites")
                .header("origin", "https://jairmeme.com.br")
                .header("access-control-request-method", "POST")
                .header("access-control-request-headers", "authorization, content-type")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        preflight_admin
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "https://jairmeme.com.br"
    );
    let headers_permitidos = preflight_admin
        .headers()
        .get("access-control-allow-headers")
        .unwrap()
        .to_str()
        .unwrap()
        .to_ascii_lowercase();
    assert_ne!(headers_permitidos, "*");
    assert!(headers_permitidos.contains("authorization"));
    assert!(headers_permitidos.contains("content-type"));

    let preflight_www = app
        .clone()
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/health")
                .header("origin", "https://www.jairmeme.com.br")
                .header("access-control-request-method", "GET")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        preflight_www
            .headers()
            .get("access-control-allow-origin")
            .unwrap(),
        "https://www.jairmeme.com.br"
    );

    let get_real = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .header("origin", "https://jairmeme.com.br")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_real.status(), StatusCode::OK);
    assert_eq!(
        get_real.headers().get("access-control-allow-origin").unwrap(),
        "https://jairmeme.com.br"
    );

    let bloqueado = app
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/health")
                .header("origin", "https://outro-site.com")
                .header("access-control-request-method", "GET")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        bloqueado
            .headers()
            .get("access-control-allow-origin")
            .is_none()
    );
}
