use axum::Json;
use axum::extract::FromRequestParts;
use axum::extract::{Path, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use chrono::Utc;

use crate::AppState;
use crate::codigo::gerar_codigo;
use crate::erro::ApiError;
use crate::model::{Confirmacao, Convite, NovoConvite, Status, normalizar_texto};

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
        .buscar(&codigo)?
        .ok_or(ApiError::NaoEncontrado)?;
    Ok(Json(convite))
}

pub async fn confirmar_presenca(
    State(state): State<AppState>,
    Path(codigo): Path<String>,
    Json(body): Json<Confirmacao>,
) -> Result<Json<Convite>, ApiError> {
    let mut convite = state
        .storage
        .buscar(&codigo)?
        .ok_or(ApiError::NaoEncontrado)?;

    convite.status = if body.confirmado {
        Status::Confirmado
    } else {
        Status::Recusado
    };
    convite.whatsapp = normalizar_texto(body.whatsapp);
    convite.email = normalizar_texto(body.email);
    convite.restricao_alimentar = normalizar_texto(body.restricao_alimentar);
    convite.mensagem = normalizar_texto(body.mensagem);
    convite.atualizado_em = Utc::now().to_rfc3339();

    state.storage.inserir(&convite)?;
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

    let agora = Utc::now().to_rfc3339();
    let mut criados = Vec::with_capacity(body.len());

    for novo in body {
        let nome = novo.nome.trim().to_string();
        if nome.is_empty() {
            return Err(ApiError::RequisicaoInvalida(
                "O nome do convidado não pode ser vazio".to_string(),
            ));
        }

        loop {
            let codigo_candidato = gerar_codigo();
            let convite = Convite {
                codigo: codigo_candidato,
                nome: nome.clone(),
                status: Status::Pendente,
                whatsapp: None,
                email: None,
                restricao_alimentar: None,
                mensagem: None,
                criado_em: agora.clone(),
                atualizado_em: agora.clone(),
            };

            if state.storage.inserir_se_ausente(&convite)? {
                criados.push(convite);
                break;
            }
        }
    }

    Ok(Json(criados))
}

pub async fn listar_convites(
    State(state): State<AppState>,
    _admin: AdminAuth,
) -> Result<Json<Vec<Convite>>, ApiError> {
    let convites = state.storage.listar()?;
    Ok(Json(convites))
}
