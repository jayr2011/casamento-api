use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use casamento_api::mercadopago::{
    ClienteMercadoPago, ErroMercadoPago, NovaPreferencia, Pagamento, PreferenciaCriada,
};
use casamento_api::storage::MemoryStorage;
use casamento_api::{
    ConfigPagamento, DEFAULT_NOTIFICATION_URL, DEFAULT_SITE_URL, build_app_com_origens,
};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use tower::ServiceExt;

const TOKEN: &str = "token-de-teste";
const SEGREDO_WEBHOOK: &str = "segredo-de-teste";

struct MpMock {
    falhar_preferencia: bool,
    pagamento: Option<Pagamento>,
}

#[async_trait::async_trait]
impl ClienteMercadoPago for MpMock {
    async fn criar_preferencia(
        &self,
        _preferencia: &NovaPreferencia,
    ) -> Result<PreferenciaCriada, ErroMercadoPago> {
        if self.falhar_preferencia {
            return Err(ErroMercadoPago::Api {
                status: 500,
                corpo: "erro simulado".to_string(),
            });
        }
        Ok(PreferenciaCriada {
            id: "pref-teste-123".to_string(),
            init_point: "https://www.mercadopago.com.br/checkout/v1/redirect?pref_id=pref-teste-123"
                .to_string(),
        })
    }

    async fn buscar_pagamento(&self, _payment_id: &str) -> Result<Pagamento, ErroMercadoPago> {
        self.pagamento.clone().ok_or(ErroMercadoPago::Api {
            status: 404,
            corpo: "nao encontrado".to_string(),
        })
    }
}

fn app_de_teste(mp: Arc<dyn ClienteMercadoPago>) -> axum::Router {
    let storage = Arc::new(MemoryStorage::new());
    let config_pagamento = ConfigPagamento {
        webhook_secret: SEGREDO_WEBHOOK.to_string(),
        notification_url: DEFAULT_NOTIFICATION_URL.to_string(),
        site_url: DEFAULT_SITE_URL.to_string(),
    };
    build_app_com_origens(storage, TOKEN.to_string(), mp, config_pagamento, vec![])
}

async fn corpo_json(response: axum::response::Response) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn req_contribuicao(body: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/contribuicoes")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn contribuicao_valida() -> Value {
    json!({
        "nome": "Maria Silva",
        "mensagem": "Felicidades ao casal!",
        "presente_id": "geladeira",
        "titulo": "Presente: Geladeira",
        "valor_centavos": 15000
    })
}

fn assinatura_valida(data_id: &str, request_id: &str, ts: &str) -> String {
    let manifest = format!("id:{data_id};request-id:{request_id};ts:{ts};");
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(SEGREDO_WEBHOOK.as_bytes()).unwrap();
    mac.update(manifest.as_bytes());
    let v1 = hex::encode(mac.finalize().into_bytes());
    format!("ts={ts},v1={v1}")
}

fn req_webhook(
    data_id: &str,
    tipo: &str,
    x_signature: &str,
    request_id: &str,
) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(format!(
            "/webhooks/mercadopago?data.id={data_id}&type={tipo}"
        ))
        .header("content-type", "application/json")
        .header("x-signature", x_signature)
        .header("x-request-id", request_id)
        .body(Body::from(
            json!({ "type": tipo, "data": { "id": data_id } }).to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn criar_contribuicao_retorna_init_point() {
    let mp = Arc::new(MpMock {
        falhar_preferencia: false,
        pagamento: None,
    });
    let app = app_de_teste(mp);

    let response = app
        .oneshot(req_contribuicao(contribuicao_valida()))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    let corpo = corpo_json(response).await;
    assert!(corpo["id"].as_str().unwrap().len() > 10);
    assert!(
        corpo["init_point"]
            .as_str()
            .unwrap()
            .starts_with("https://www.mercadopago.com.br/")
    );
}

#[tokio::test]
async fn criar_contribuicao_valida_campos() {
    let mp = Arc::new(MpMock {
        falhar_preferencia: false,
        pagamento: None,
    });

    let casos = [
        json!({ "nome": "M", "titulo": "Presente", "valor_centavos": 15000 }),
        json!({ "nome": "Maria Silva", "titulo": "", "valor_centavos": 15000 }),
        json!({ "nome": "Maria Silva", "titulo": "Presente", "valor_centavos": 50 }),
        json!({ "nome": "Maria Silva", "titulo": "Presente", "valor_centavos": 0 }),
    ];

    for caso in casos {
        let app = app_de_teste(mp.clone());
        let response = app.oneshot(req_contribuicao(caso)).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn criar_contribuicao_falha_no_mercadopago_retorna_500() {
    let mp = Arc::new(MpMock {
        falhar_preferencia: true,
        pagamento: None,
    });
    let app = app_de_teste(mp);

    let response = app
        .oneshot(req_contribuicao(contribuicao_valida()))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn webhook_assinatura_invalida_retorna_401() {
    let mp = Arc::new(MpMock {
        falhar_preferencia: false,
        pagamento: None,
    });
    let app = app_de_teste(mp);

    let response = app
        .oneshot(req_webhook("123456", "payment", "ts=1,v1=invalida", "req-1"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn webhook_tipo_diferente_de_payment_e_ignorado() {
    let mp = Arc::new(MpMock {
        falhar_preferencia: false,
        pagamento: None,
    });
    let app = app_de_teste(mp);

    let response = app
        .oneshot(req_webhook("123456", "merchant_order", "ts=1,v1=qualquer", "req-1"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn webhook_valido_atualiza_status_da_contribuicao() {
    let mp_criacao = Arc::new(MpMock {
        falhar_preferencia: false,
        pagamento: None,
    });
    let storage = Arc::new(MemoryStorage::new());
    let config_pagamento = ConfigPagamento {
        webhook_secret: SEGREDO_WEBHOOK.to_string(),
        notification_url: DEFAULT_NOTIFICATION_URL.to_string(),
        site_url: DEFAULT_SITE_URL.to_string(),
    };

    let app_criacao = build_app_com_origens(
        storage.clone(),
        TOKEN.to_string(),
        mp_criacao,
        config_pagamento.clone(),
        vec![],
    );
    let response = app_criacao
        .oneshot(req_contribuicao(contribuicao_valida()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let corpo = corpo_json(response).await;
    let contribuicao_id = corpo["id"].as_str().unwrap().to_string();

    let pagamento = Pagamento {
        id: 987654321,
        status: "approved".to_string(),
        external_reference: Some(contribuicao_id.clone()),
    };
    let mp_webhook = Arc::new(MpMock {
        falhar_preferencia: false,
        pagamento: Some(pagamento),
    });
    let app_webhook = build_app_com_origens(
        storage.clone(),
        TOKEN.to_string(),
        mp_webhook,
        config_pagamento,
        vec![],
    );

    let data_id = "987654321";
    let request_id = "req-webhook-1";
    let ts = "1700000000000";
    let x_signature = assinatura_valida(data_id, request_id, ts);

    let response = app_webhook
        .oneshot(req_webhook(data_id, "payment", &x_signature, request_id))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    use casamento_api::storage::RepositorioContribuicoes;
    let contribuicao = storage
        .buscar_contribuicao(&contribuicao_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        contribuicao.status,
        casamento_api::model::StatusContribuicao::Aprovado
    );
}

#[tokio::test]
async fn webhook_pagamento_sem_referencia_e_ignorado() {
    let pagamento = Pagamento {
        id: 111,
        status: "approved".to_string(),
        external_reference: None,
    };
    let mp = Arc::new(MpMock {
        falhar_preferencia: false,
        pagamento: Some(pagamento),
    });
    let app = app_de_teste(mp);

    let data_id = "111";
    let request_id = "req-2";
    let ts = "1700000000000";
    let x_signature = assinatura_valida(data_id, request_id, ts);

    let response = app
        .oneshot(req_webhook(data_id, "payment", &x_signature, request_id))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}
