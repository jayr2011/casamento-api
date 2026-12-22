use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

use crate::codigo::gerar_codigo;
use crate::model::{Convite, Status};

#[derive(Debug)]
pub enum ErroStorage {
    Banco(sqlx::Error),
    Configuracao(String),
    DadosInvalidos(String),
}

impl fmt::Display for ErroStorage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroStorage::Banco(err) => write!(f, "erro no banco de dados: {err}"),
            ErroStorage::Configuracao(msg) => write!(f, "erro de configuração do banco: {msg}"),
            ErroStorage::DadosInvalidos(msg) => write!(f, "dados inválidos no banco: {msg}"),
        }
    }
}

impl Error for ErroStorage {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ErroStorage::Banco(err) => Some(err),
            ErroStorage::Configuracao(_) | ErroStorage::DadosInvalidos(_) => None,
        }
    }
}

impl From<sqlx::Error> for ErroStorage {
    fn from(err: sqlx::Error) -> Self {
        ErroStorage::Banco(err)
    }
}

#[derive(Debug, Clone)]
pub struct AtualizacaoConfirmacao {
    pub status: Status,
    pub whatsapp: Option<Option<String>>,
    pub email: Option<Option<String>>,
    pub restricao_alimentar: Option<Option<String>>,
    pub mensagem: Option<Option<String>>,
    pub atualizado_em: DateTime<Utc>,
}

#[async_trait]
pub trait RepositorioConvites: Send + Sync {
    async fn inserir_se_ausente(&self, convite: &Convite) -> Result<bool, ErroStorage>;
    async fn criar_lote(&self, nomes: &[String]) -> Result<Vec<Convite>, ErroStorage>;
    async fn buscar(&self, codigo: &str) -> Result<Option<Convite>, ErroStorage>;
    async fn atualizar_confirmacao(
        &self,
        codigo: &str,
        dados: &AtualizacaoConfirmacao,
    ) -> Result<Option<Convite>, ErroStorage>;
    async fn listar(&self) -> Result<Vec<Convite>, ErroStorage>;
}

#[derive(sqlx::FromRow)]
struct ConviteRow {
    codigo: String,
    nome: String,
    status: String,
    whatsapp: Option<String>,
    email: Option<String>,
    restricao_alimentar: Option<String>,
    mensagem: Option<String>,
    criado_em: DateTime<Utc>,
    atualizado_em: DateTime<Utc>,
}

impl TryFrom<ConviteRow> for Convite {
    type Error = ErroStorage;

    fn try_from(row: ConviteRow) -> Result<Self, Self::Error> {
        let status = Status::from_db(&row.status).ok_or_else(|| {
            ErroStorage::DadosInvalidos(format!("status desconhecido: {}", row.status))
        })?;
        Ok(Convite {
            codigo: row.codigo,
            nome: row.nome,
            status,
            whatsapp: row.whatsapp,
            email: row.email,
            restricao_alimentar: row.restricao_alimentar,
            mensagem: row.mensagem,
            criado_em: row.criado_em.to_rfc3339(),
            atualizado_em: row.atualizado_em.to_rfc3339(),
        })
    }
}

fn parse_data_utc(valor: &str, campo: &str) -> Result<DateTime<Utc>, ErroStorage> {
    DateTime::parse_from_rfc3339(valor)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| ErroStorage::DadosInvalidos(format!("data inválida em '{campo}': {e}")))
}

#[derive(Clone)]
pub struct PostgresStorage {
    pool: PgPool,
}

impl PostgresStorage {
    pub async fn conectar(database_url: &str) -> Result<Self, ErroStorage> {
        let options = PgConnectOptions::from_str(database_url)
            .map_err(|e| ErroStorage::Configuracao(e.to_string()))?
            // Desabilita cache de prepared statements para compatibilidade com
            // o Transaction Pooler do Supabase (Supavisor, porta 6543).
            .statement_cache_capacity(0);

        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(10))
            .connect_with(options)
            .await?;

        Ok(Self { pool })
    }

    pub async fn remover_por_codigo(&self, codigo: &str) -> Result<(), ErroStorage> {
        sqlx::query("DELETE FROM public.convites WHERE codigo = $1")
            .bind(codigo)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn fechar(&self) {
        self.pool.close().await;
    }
}

#[async_trait]
impl RepositorioConvites for PostgresStorage {
    async fn inserir_se_ausente(&self, convite: &Convite) -> Result<bool, ErroStorage> {
        let criado_em = parse_data_utc(&convite.criado_em, "criado_em")?;
        let atualizado_em = parse_data_utc(&convite.atualizado_em, "atualizado_em")?;

        let row: Option<(String,)> = sqlx::query_as(
            "INSERT INTO public.convites \
             (codigo, nome, status, whatsapp, email, restricao_alimentar, mensagem, criado_em, atualizado_em) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             ON CONFLICT (codigo) DO NOTHING \
             RETURNING codigo",
        )
        .bind(&convite.codigo)
        .bind(&convite.nome)
        .bind(convite.status.as_str())
        .bind(&convite.whatsapp)
        .bind(&convite.email)
        .bind(&convite.restricao_alimentar)
        .bind(&convite.mensagem)
        .bind(criado_em)
        .bind(atualizado_em)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.is_some())
    }

    async fn criar_lote(&self, nomes: &[String]) -> Result<Vec<Convite>, ErroStorage> {
        let mut tx = self.pool.begin().await?;
        let agora = Utc::now();
        let mut criados = Vec::with_capacity(nomes.len());

        for nome in nomes {
            loop {
                let codigo_candidato = gerar_codigo();
                let row: Option<ConviteRow> = sqlx::query_as(
                    "INSERT INTO public.convites (codigo, nome, status, criado_em, atualizado_em) \
                     VALUES ($1, $2, 'pendente', $3, $3) \
                     ON CONFLICT (codigo) DO NOTHING \
                     RETURNING codigo, nome, status, whatsapp, email, restricao_alimentar, mensagem, criado_em, atualizado_em",
                )
                .bind(&codigo_candidato)
                .bind(nome)
                .bind(agora)
                .fetch_optional(&mut *tx)
                .await?;

                if let Some(row) = row {
                    criados.push(row.try_into()?);
                    break;
                }
            }
        }

        tx.commit().await?;
        Ok(criados)
    }

    async fn buscar(&self, codigo: &str) -> Result<Option<Convite>, ErroStorage> {
        let row: Option<ConviteRow> = sqlx::query_as(
            "SELECT codigo, nome, status, whatsapp, email, restricao_alimentar, mensagem, criado_em, atualizado_em \
             FROM public.convites \
             WHERE codigo = $1",
        )
        .bind(codigo)
        .fetch_optional(&self.pool)
        .await?;

        row.map(TryInto::try_into).transpose()
    }

    async fn atualizar_confirmacao(
        &self,
        codigo: &str,
        dados: &AtualizacaoConfirmacao,
    ) -> Result<Option<Convite>, ErroStorage> {
        let row: Option<ConviteRow> = sqlx::query_as(
            "UPDATE public.convites \
             SET status = $2, \
                 whatsapp = CASE WHEN $3 THEN $4 ELSE whatsapp END, \
                 email = CASE WHEN $5 THEN $6 ELSE email END, \
                 restricao_alimentar = CASE WHEN $7 THEN $8 ELSE restricao_alimentar END, \
                 mensagem = CASE WHEN $9 THEN $10 ELSE mensagem END, \
                 atualizado_em = $11 \
             WHERE codigo = $1 \
             RETURNING codigo, nome, status, whatsapp, email, restricao_alimentar, mensagem, criado_em, atualizado_em",
        )
        .bind(codigo)
        .bind(dados.status.as_str())
        .bind(dados.whatsapp.is_some())
        .bind(dados.whatsapp.clone().flatten())
        .bind(dados.email.is_some())
        .bind(dados.email.clone().flatten())
        .bind(dados.restricao_alimentar.is_some())
        .bind(dados.restricao_alimentar.clone().flatten())
        .bind(dados.mensagem.is_some())
        .bind(dados.mensagem.clone().flatten())
        .bind(dados.atualizado_em)
        .fetch_optional(&self.pool)
        .await?;

        row.map(TryInto::try_into).transpose()
    }

    async fn listar(&self) -> Result<Vec<Convite>, ErroStorage> {
        let rows: Vec<ConviteRow> = sqlx::query_as(
            "SELECT codigo, nome, status, whatsapp, email, restricao_alimentar, mensagem, criado_em, atualizado_em \
             FROM public.convites \
             ORDER BY nome ASC",
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TryInto::try_into).collect()
    }
}

#[derive(Clone, Default)]
pub struct MemoryStorage {
    dados: Arc<RwLock<HashMap<String, Convite>>>,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl RepositorioConvites for MemoryStorage {
    async fn inserir_se_ausente(&self, convite: &Convite) -> Result<bool, ErroStorage> {
        let mut mapa = self
            .dados
            .write()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        if mapa.contains_key(&convite.codigo) {
            return Ok(false);
        }
        mapa.insert(convite.codigo.clone(), convite.clone());
        Ok(true)
    }

    async fn criar_lote(&self, nomes: &[String]) -> Result<Vec<Convite>, ErroStorage> {
        let mut mapa = self
            .dados
            .write()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        let agora = Utc::now().to_rfc3339();
        let mut criados = Vec::with_capacity(nomes.len());

        for nome in nomes {
            loop {
                let codigo = gerar_codigo();
                if mapa.contains_key(&codigo) {
                    continue;
                }
                let convite = Convite {
                    codigo: codigo.clone(),
                    nome: nome.clone(),
                    status: Status::Pendente,
                    whatsapp: None,
                    email: None,
                    restricao_alimentar: None,
                    mensagem: None,
                    criado_em: agora.clone(),
                    atualizado_em: agora.clone(),
                };
                mapa.insert(codigo, convite.clone());
                criados.push(convite);
                break;
            }
        }

        Ok(criados)
    }

    async fn buscar(&self, codigo: &str) -> Result<Option<Convite>, ErroStorage> {
        let mapa = self
            .dados
            .read()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        Ok(mapa.get(codigo).cloned())
    }

    async fn atualizar_confirmacao(
        &self,
        codigo: &str,
        dados: &AtualizacaoConfirmacao,
    ) -> Result<Option<Convite>, ErroStorage> {
        let mut mapa = self
            .dados
            .write()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        let Some(convite) = mapa.get_mut(codigo) else {
            return Ok(None);
        };
        convite.status = dados.status;
        if let Some(valor) = &dados.whatsapp {
            convite.whatsapp = valor.clone();
        }
        if let Some(valor) = &dados.email {
            convite.email = valor.clone();
        }
        if let Some(valor) = &dados.restricao_alimentar {
            convite.restricao_alimentar = valor.clone();
        }
        if let Some(valor) = &dados.mensagem {
            convite.mensagem = valor.clone();
        }
        convite.atualizado_em = dados.atualizado_em.to_rfc3339();
        Ok(Some(convite.clone()))
    }

    async fn listar(&self) -> Result<Vec<Convite>, ErroStorage> {
        let mapa = self
            .dados
            .read()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        let mut convites: Vec<Convite> = mapa.values().cloned().collect();
        convites.sort_by(|a, b| a.nome.cmp(&b.nome));
        Ok(convites)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convite_de_teste(codigo: &str, nome: &str) -> Convite {
        Convite {
            codigo: codigo.to_string(),
            nome: nome.to_string(),
            status: Status::Pendente,
            whatsapp: None,
            email: None,
            restricao_alimentar: None,
            mensagem: None,
            criado_em: "2026-12-17T00:00:00Z".to_string(),
            atualizado_em: "2026-12-17T00:00:00Z".to_string(),
        }
    }

    #[tokio::test]
    async fn inserir_se_ausente_nao_sobrescreve_convite_existente() {
        let storage = MemoryStorage::new();
        let original = convite_de_teste("ABC12345", "Maria Silva");
        assert!(storage.inserir_se_ausente(&original).await.unwrap());

        let mut colisao = convite_de_teste("ABC12345", "Outra Pessoa");
        colisao.status = Status::Confirmado;
        assert!(!storage.inserir_se_ausente(&colisao).await.unwrap());

        let gravado = storage.buscar("ABC12345").await.unwrap().unwrap();
        assert_eq!(gravado.nome, "Maria Silva");
        assert_eq!(gravado.status, Status::Pendente);
    }

    #[tokio::test]
    #[ignore = "requer TEST_DATABASE_URL apontando para Postgres"]
    async fn postgres_fluxo_completo() {
        let url = std::env::var("TEST_DATABASE_URL")
            .expect("defina TEST_DATABASE_URL para executar este teste");
        let storage = PostgresStorage::conectar(&url).await.unwrap();
        let codigo = format!("TST{}", &gerar_codigo()[..5]);
        let convite = convite_de_teste(&codigo, "Teste Integracao");

        assert!(storage.inserir_se_ausente(&convite).await.unwrap());
        let storage_teste = storage.clone();
        let codigo_teste = codigo.clone();
        let resultado = tokio::spawn(async move {
            assert!(!storage_teste.inserir_se_ausente(&convite).await.unwrap());

            let encontrado = storage_teste.buscar(&codigo_teste).await.unwrap().unwrap();
            assert_eq!(encontrado.nome, "Teste Integracao");
            assert_eq!(encontrado.status, Status::Pendente);

            let atualizado = storage_teste
                .atualizar_confirmacao(
                    &codigo_teste,
                    &AtualizacaoConfirmacao {
                        status: Status::Confirmado,
                        whatsapp: Some(Some("11999998888".to_string())),
                        email: Some(Some("teste@exemplo.com".to_string())),
                        restricao_alimentar: None,
                        mensagem: Some(Some("Confirmado no teste".to_string())),
                        atualizado_em: Utc::now(),
                    },
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(atualizado.status, Status::Confirmado);
            assert_eq!(atualizado.whatsapp.as_deref(), Some("11999998888"));

            let preservado = storage_teste
                .atualizar_confirmacao(
                    &codigo_teste,
                    &AtualizacaoConfirmacao {
                        status: Status::Confirmado,
                        whatsapp: None,
                        email: Some(None),
                        restricao_alimentar: None,
                        mensagem: None,
                        atualizado_em: Utc::now(),
                    },
                )
                .await
                .unwrap()
                .unwrap();
            assert_eq!(preservado.whatsapp.as_deref(), Some("11999998888"));
            assert_eq!(preservado.email, None);
            assert_eq!(preservado.mensagem.as_deref(), Some("Confirmado no teste"));

            let lista = storage_teste.listar().await.unwrap();
            assert!(lista.iter().any(|c| c.codigo == codigo_teste));
        })
        .await;

        let _ = storage.remover_por_codigo(&codigo).await;
        if let Err(err) = resultado {
            std::panic::resume_unwind(err.into_panic());
        }
    }
}
