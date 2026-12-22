use axum::Json;
use axum::extract::FromRequestParts;
use axum::extract::{Path, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use chrono::Utc;

use crate::AppState;
use crate::erro::ApiError;
use crate::model::{
    Confirmacao, Convite, ConvitePublico, NovoConvite, Status, normalizar_campo_opcional,
};
use crate::storage::AtualizacaoConfirmacao;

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
) -> Result<Json<ConvitePublico>, ApiError> {
    let convite = state
        .storage
        .buscar(&codigo)
        .await?
        .ok_or(ApiError::NaoEncontrado)?;
    Ok(Json(convite.into()))
}

pub async fn confirmar_presenca(
    State(state): State<AppState>,
    Path(codigo): Path<String>,
    Json(body): Json<Confirmacao>,
) -> Result<Json<ConvitePublico>, ApiError> {
    let dados = AtualizacaoConfirmacao {
        status: if body.confirmado {
            Status::Confirmado
        } else {
            Status::Recusado
        },
        whatsapp: normalizar_campo_opcional(body.whatsapp),
        email: normalizar_campo_opcional(body.email),
        restricao_alimentar: normalizar_campo_opcional(body.restricao_alimentar),
        mensagem: normalizar_campo_opcional(body.mensagem),
        atualizado_em: Utc::now(),
    };

    let convite = state
        .storage
        .atualizar_confirmacao(&codigo, &dados)
        .await?
        .ok_or(ApiError::NaoEncontrado)?;
    Ok(Json(convite.into()))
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
