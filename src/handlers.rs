use axum::Json;
use axum::body::Bytes;
use axum::extract::FromRequestParts;
use axum::extract::{Path, Query, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::erro::ApiError;
use crate::mercadopago::{BackUrls, ItemPreferencia, NovaPreferencia, validar_assinatura_webhook};
use crate::model::{
    Confirmacao, Contribuicao, ContribuicaoCriada, Convite, NovaContribuicao, NovoConvite, Status,
    StatusContribuicao,
};

pub struct AdminAuth;

impl FromRequestParts<AppState> for AdminAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let autorizacao = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let esperado = format!("Bearer {}", state.admin_token);
        if autorizacao == esperado {
            Ok(AdminAuth)
        } else {
            Err(ApiError::NaoAutorizado)
        }
    }
}

pub async fn health() -> &'static str {
    "ok"
}

pub async fn obter_convite(
    State(state): State<AppState>,
    Path(codigo): Path<String>,
) -> Result<Json<Convite>, ApiError> {
    let convite = state
        .storage
        .buscar(&codigo)
        .await?
        .ok_or(ApiError::NaoEncontrado)?;
    Ok(Json(convite))
}

pub async fn confirmar_presenca(
    State(state): State<AppState>,
    Path(codigo): Path<String>,
    Json(body): Json<Confirmacao>,
) -> Result<Json<Convite>, ApiError> {
    let status = if body.confirmado {
        Status::Confirmado
    } else {
        Status::Recusado
    };

    let convite = state
        .storage
        .atualizar_confirmacao(&codigo, status)
        .await?
        .ok_or(ApiError::NaoEncontrado)?;
    Ok(Json(convite))
}

pub async fn criar_convites(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Json(body): Json<Vec<NovoConvite>>,
) -> Result<Json<Vec<Convite>>, ApiError> {
    if body.is_empty() {
        return Err(ApiError::RequisicaoInvalida(
            "A lista de convites não pode ser vazia".to_string(),
        ));
    }

    let mut nomes = Vec::with_capacity(body.len());
    for novo in body {
        let nome = novo.nome.trim().to_string();
        if nome.is_empty() {
            return Err(ApiError::RequisicaoInvalida(
                "O nome do convidado não pode ser vazio".to_string(),
            ));
        }
        nomes.push(nome);
    }

    let criados = state.storage.criar_lote(&nomes).await?;
    Ok(Json(criados))
}

pub async fn listar_convites(
    State(state): State<AppState>,
    _admin: AdminAuth,
) -> Result<Json<Vec<Convite>>, ApiError> {
    let convites = state.storage.listar().await?;
    Ok(Json(convites))
}

pub async fn excluir_convite(
    State(state): State<AppState>,
    _admin: AdminAuth,
    Path(codigo): Path<String>,
) -> Result<axum::http::StatusCode, ApiError> {
    let excluido = state.storage.excluir(&codigo).await?;
    if excluido {
        Ok(axum::http::StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::NaoEncontrado)
    }
}

const VALOR_MINIMO_CENTAVOS: i64 = 100;
const VALOR_MAXIMO_CENTAVOS: i64 = 10_000_000;

pub async fn criar_contribuicao(
    State(state): State<AppState>,
    Json(body): Json<NovaContribuicao>,
) -> Result<(StatusCode, Json<ContribuicaoCriada>), ApiError> {
    let nome = body.nome.trim().to_string();
    if nome.len() < 2 || nome.len() > 120 {
        return Err(ApiError::RequisicaoInvalida(
            "O nome deve ter entre 2 e 120 caracteres".to_string(),
        ));
    }
    let titulo = body.titulo.trim().to_string();
    if titulo.is_empty() || titulo.len() > 100 {
        return Err(ApiError::RequisicaoInvalida(
            "O título do presente não pode ser vazio nem exceder 100 caracteres".to_string(),
        ));
    }
    if !(VALOR_MINIMO_CENTAVOS..=VALOR_MAXIMO_CENTAVOS).contains(&body.valor_centavos) {
        return Err(ApiError::RequisicaoInvalida(
            "O valor da contribuição deve ser de no mínimo R$ 1,00".to_string(),
        ));
    }
    let mensagem = body
        .mensagem
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty());
    if let Some(ref m) = mensagem
        && m.len() > 500
    {
        return Err(ApiError::RequisicaoInvalida(
            "A mensagem não pode exceder 500 caracteres".to_string(),
        ));
    }
    let presente_id = body
        .presente_id
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    if let Some(ref p) = presente_id
        && p.len() > 60
    {
        return Err(ApiError::RequisicaoInvalida(
            "Identificador de presente inválido".to_string(),
        ));
    }

    let id = Uuid::new_v4().to_string();
    let site_url = state.config_pagamento.site_url.trim_end_matches('/');
    let preferencia = NovaPreferencia {
        items: vec![ItemPreferencia {
            title: titulo.clone(),
            quantity: 1,
            unit_price: body.valor_centavos as f64 / 100.0,
            currency_id: "BRL".to_string(),
        }],
        external_reference: id.clone(),
        back_urls: BackUrls {
            success: format!("{site_url}/obrigado?resultado=sucesso"),
            pending: format!("{site_url}/obrigado?resultado=pendente"),
            failure: format!("{site_url}/obrigado?resultado=falha"),
        },
        auto_return: "approved".to_string(),
        notification_url: state.config_pagamento.notification_url.clone(),
        statement_descriptor: "JAIR E AIMEE".to_string(),
    };

    let criada = state.mp.criar_preferencia(&preferencia).await.map_err(|e| {
        tracing::error!(error = %e, "falha ao criar preferência no Mercado Pago");
        ApiError::Interno
    })?;

    let agora = Utc::now().to_rfc3339();
    let contribuicao = Contribuicao {
        id: id.clone(),
        nome,
        mensagem,
        presente_id,
        titulo,
        valor_centavos: body.valor_centavos,
        status: StatusContribuicao::Pendente,
        criado_em: agora.clone(),
        atualizado_em: agora,
    };

    state
        .storage
        .criar_contribuicao(&contribuicao, &criada.id)
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(ContribuicaoCriada {
            id,
            init_point: criada.init_point,
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct WebhookParams {
    #[serde(rename = "data.id")]
    pub data_id: Option<String>,
    #[serde(rename = "type")]
    pub tipo: Option<String>,
}

pub async fn webhook_mercadopago(
    State(state): State<AppState>,
    Query(params): Query<WebhookParams>,
    headers: HeaderMap,
    corpo: Bytes,
) -> Result<StatusCode, ApiError> {
    let tipo = params.tipo.clone().or_else(|| {
        serde_json::from_slice::<serde_json::Value>(&corpo)
            .ok()
            .and_then(|v| v.get("type")?.as_str().map(str::to_string))
    });

    if tipo.as_deref() != Some("payment") {
        return Ok(StatusCode::OK);
    }

    let Some(data_id) = params.data_id.clone() else {
        tracing::warn!("webhook sem data.id na query string");
        return Err(ApiError::RequisicaoInvalida(
            "data.id ausente".to_string(),
        ));
    };

    let x_signature = headers
        .get("x-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let x_request_id = headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if !validar_assinatura_webhook(
        &state.config_pagamento.webhook_secret,
        &data_id,
        x_request_id,
        x_signature,
    ) {
        tracing::warn!(
            data_id = %data_id,
            x_request_id = %x_request_id,
            x_signature = %x_signature,
            assinatura_presente = !x_signature.is_empty(),
            "assinatura de webhook inválida"
        );
        return Err(ApiError::NaoAutorizado);
    }

    let pagamento = state.mp.buscar_pagamento(&data_id).await.map_err(|e| {
        tracing::error!(error = %e, payment_id = %data_id, "falha ao consultar pagamento no Mercado Pago");
        ApiError::Interno
    })?;

    let Some(referencia) = pagamento.external_reference.clone() else {
        tracing::info!(payment_id = %data_id, "pagamento sem external_reference, ignorado");
        return Ok(StatusCode::OK);
    };

    let status = pagamento.status_contribuicao();
    let atualizado = state
        .storage
        .atualizar_status_contribuicao(&referencia, status, pagamento.id)
        .await?;

    if atualizado {
        tracing::info!(
            contribuicao = %referencia,
            status = status.as_str(),
            "status de contribuição atualizado via webhook"
        );
    } else {
        tracing::info!(
            contribuicao = %referencia,
            "contribuição não encontrada para external_reference, ignorado"
        );
    }

    Ok(StatusCode::OK)
}
