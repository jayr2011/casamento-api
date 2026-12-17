use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

pub enum ApiError {
    NaoEncontrado,
    NaoAutorizado,
    RequisicaoInvalida(String),
    Interno,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, mensagem) = match self {
            ApiError::NaoEncontrado => {
                (StatusCode::NOT_FOUND, "Convite não encontrado".to_string())
            }
            ApiError::NaoAutorizado => (StatusCode::UNAUTHORIZED, "Não autorizado".to_string()),
            ApiError::RequisicaoInvalida(msg) => (StatusCode::BAD_REQUEST, msg),
            ApiError::Interno => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Erro interno".to_string(),
            ),
        };
        (status, Json(json!({ "erro": mensagem }))).into_response()
    }
}

impl From<redb::Error> for ApiError {
    fn from(err: redb::Error) -> Self {
        tracing::error!(error = %err, "erro no banco de dados");
        ApiError::Interno
    }
}

impl From<redb::DatabaseError> for ApiError {
    fn from(err: redb::DatabaseError) -> Self {
        tracing::error!(error = %err, "erro no banco de dados");
        ApiError::Interno
    }
}

impl From<redb::TransactionError> for ApiError {
    fn from(err: redb::TransactionError) -> Self {
        tracing::error!(error = %err, "erro de transação no banco");
        ApiError::Interno
    }
}

impl From<redb::TableError> for ApiError {
    fn from(err: redb::TableError) -> Self {
        tracing::error!(error = %err, "erro de tabela no banco");
        ApiError::Interno
    }
}

impl From<redb::CommitError> for ApiError {
    fn from(err: redb::CommitError) -> Self {
        tracing::error!(error = %err, "erro de commit no banco");
        ApiError::Interno
    }
}

impl From<redb::StorageError> for ApiError {
    fn from(err: redb::StorageError) -> Self {
        tracing::error!(error = %err, "erro de storage no banco");
        ApiError::Interno
    }
}

impl From<crate::storage::ErroStorage> for ApiError {
    fn from(err: crate::storage::ErroStorage) -> Self {
        tracing::error!(error = %err, "erro no armazenamento");
        ApiError::Interno
    }
}
