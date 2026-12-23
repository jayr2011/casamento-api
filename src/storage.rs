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
use crate::model::{Contribuicao, Convite, Status, StatusContribuicao};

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

#[async_trait]
pub trait RepositorioConvites: Send + Sync {
    async fn inserir_se_ausente(&self, convite: &Convite) -> Result<bool, ErroStorage>;
    async fn criar_lote(&self, nomes: &[String]) -> Result<Vec<Convite>, ErroStorage>;
    async fn buscar(&self, codigo: &str) -> Result<Option<Convite>, ErroStorage>;
    async fn atualizar_confirmacao(
        &self,
        codigo: &str,
        status: Status,
    ) -> Result<Option<Convite>, ErroStorage>;
    async fn listar(&self) -> Result<Vec<Convite>, ErroStorage>;
    async fn excluir(&self, codigo: &str) -> Result<bool, ErroStorage>;
}

#[async_trait]
pub trait RepositorioContribuicoes: Send + Sync {
    async fn criar_contribuicao(
        &self,
        contribuicao: &Contribuicao,
        preference_id: &str,
    ) -> Result<(), ErroStorage>;
    async fn buscar_contribuicao(&self, id: &str) -> Result<Option<Contribuicao>, ErroStorage>;
    async fn atualizar_status_contribuicao(
        &self,
        id: &str,
        status: StatusContribuicao,
        payment_id: i64,
    ) -> Result<bool, ErroStorage>;
}

pub trait Repositorio: RepositorioConvites + RepositorioContribuicoes {}

impl<T> Repositorio for T where T: RepositorioConvites + RepositorioContribuicoes {}

#[derive(sqlx::FromRow)]
struct ConviteRow {
    codigo: String,
    nome: String,
    status: String,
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
             (codigo, nome, status, criado_em, atualizado_em) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (codigo) DO NOTHING \
             RETURNING codigo",
        )
        .bind(&convite.codigo)
        .bind(&convite.nome)
        .bind(convite.status.as_str())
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
                     RETURNING codigo, nome, status, criado_em, atualizado_em",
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
            "SELECT codigo, nome, status, criado_em, atualizado_em \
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
        status: Status,
    ) -> Result<Option<Convite>, ErroStorage> {
        let row: Option<ConviteRow> = sqlx::query_as(
            "UPDATE public.convites \
             SET status = $2, atualizado_em = $3 \
             WHERE codigo = $1 \
             RETURNING codigo, nome, status, criado_em, atualizado_em",
        )
        .bind(codigo)
        .bind(status.as_str())
        .bind(Utc::now())
        .fetch_optional(&self.pool)
        .await?;

        row.map(TryInto::try_into).transpose()
    }

    async fn listar(&self) -> Result<Vec<Convite>, ErroStorage> {
        let rows: Vec<ConviteRow> = sqlx::query_as(
            "SELECT codigo, nome, status, criado_em, atualizado_em \
             FROM public.convites \
             ORDER BY nome ASC",
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn excluir(&self, codigo: &str) -> Result<bool, ErroStorage> {
        let resultado = sqlx::query("DELETE FROM public.convites WHERE codigo = $1")
            .bind(codigo)
            .execute(&self.pool)
            .await?;
        Ok(resultado.rows_affected() > 0)
    }
}

#[derive(sqlx::FromRow)]
struct ContribuicaoRow {
    id: String,
    nome: String,
    mensagem: Option<String>,
    presente_id: Option<String>,
    titulo: String,
    valor_centavos: i32,
    status: String,
    criado_em: DateTime<Utc>,
    atualizado_em: DateTime<Utc>,
}

impl TryFrom<ContribuicaoRow> for Contribuicao {
    type Error = ErroStorage;

    fn try_from(row: ContribuicaoRow) -> Result<Self, Self::Error> {
        let status = StatusContribuicao::from_db(&row.status).ok_or_else(|| {
            ErroStorage::DadosInvalidos(format!(
                "status de contribuição desconhecido: {}",
                row.status
            ))
        })?;
        Ok(Contribuicao {
            id: row.id,
            nome: row.nome,
            mensagem: row.mensagem,
            presente_id: row.presente_id,
            titulo: row.titulo,
            valor_centavos: i64::from(row.valor_centavos),
            status,
            criado_em: row.criado_em.to_rfc3339(),
            atualizado_em: row.atualizado_em.to_rfc3339(),
        })
    }
}

#[async_trait]
impl RepositorioContribuicoes for PostgresStorage {
    async fn criar_contribuicao(
        &self,
        contribuicao: &Contribuicao,
        preference_id: &str,
    ) -> Result<(), ErroStorage> {
        let criado_em = parse_data_utc(&contribuicao.criado_em, "criado_em")?;
        let atualizado_em = parse_data_utc(&contribuicao.atualizado_em, "atualizado_em")?;
        let valor_centavos = i32::try_from(contribuicao.valor_centavos)
            .map_err(|_| ErroStorage::DadosInvalidos("valor_centavos excede o limite".to_string()))?;

        sqlx::query(
            "INSERT INTO public.contribuicoes \
             (id, nome, mensagem, presente_id, titulo, valor_centavos, status, preference_id, criado_em, atualizado_em) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(&contribuicao.id)
        .bind(&contribuicao.nome)
        .bind(&contribuicao.mensagem)
        .bind(&contribuicao.presente_id)
        .bind(&contribuicao.titulo)
        .bind(valor_centavos)
        .bind(contribuicao.status.as_str())
        .bind(preference_id)
        .bind(criado_em)
        .bind(atualizado_em)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    async fn buscar_contribuicao(&self, id: &str) -> Result<Option<Contribuicao>, ErroStorage> {
        let row: Option<ContribuicaoRow> = sqlx::query_as(
            "SELECT id, nome, mensagem, presente_id, titulo, valor_centavos, status, criado_em, atualizado_em \
             FROM public.contribuicoes \
             WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        row.map(TryInto::try_into).transpose()
    }

    async fn atualizar_status_contribuicao(
        &self,
        id: &str,
        status: StatusContribuicao,
        payment_id: i64,
    ) -> Result<bool, ErroStorage> {
        let row: Option<(String,)> = sqlx::query_as(
            "UPDATE public.contribuicoes \
             SET status = $2, payment_id = $3, atualizado_em = $4 \
             WHERE id = $1 \
             RETURNING id",
        )
        .bind(id)
        .bind(status.as_str())
        .bind(payment_id)
        .bind(Utc::now())
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.is_some())
    }
}

#[derive(Clone, Default)]
pub struct MemoryStorage {
    dados: Arc<RwLock<HashMap<String, Convite>>>,
    contribuicoes: Arc<RwLock<HashMap<String, Contribuicao>>>,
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
        status: Status,
    ) -> Result<Option<Convite>, ErroStorage> {
        let mut mapa = self
            .dados
            .write()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        let Some(convite) = mapa.get_mut(codigo) else {
            return Ok(None);
        };
        convite.status = status;
        convite.atualizado_em = Utc::now().to_rfc3339();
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

    async fn excluir(&self, codigo: &str) -> Result<bool, ErroStorage> {
        let mut mapa = self
            .dados
            .write()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        Ok(mapa.remove(codigo).is_some())
    }
}

#[async_trait]
impl RepositorioContribuicoes for MemoryStorage {
    async fn criar_contribuicao(
        &self,
        contribuicao: &Contribuicao,
        _preference_id: &str,
    ) -> Result<(), ErroStorage> {
        let mut mapa = self
            .contribuicoes
            .write()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        mapa.insert(contribuicao.id.clone(), contribuicao.clone());
        Ok(())
    }

    async fn buscar_contribuicao(&self, id: &str) -> Result<Option<Contribuicao>, ErroStorage> {
        let mapa = self
            .contribuicoes
            .read()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        Ok(mapa.get(id).cloned())
    }

    async fn atualizar_status_contribuicao(
        &self,
        id: &str,
        status: StatusContribuicao,
        _payment_id: i64,
    ) -> Result<bool, ErroStorage> {
        let mut mapa = self
            .contribuicoes
            .write()
            .map_err(|_| ErroStorage::DadosInvalidos("lock de memória corrompido".to_string()))?;
        let Some(contribuicao) = mapa.get_mut(id) else {
            return Ok(false);
        };
        contribuicao.status = status;
        contribuicao.atualizado_em = Utc::now().to_rfc3339();
        Ok(true)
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
                .atualizar_confirmacao(&codigo_teste, Status::Confirmado)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(atualizado.status, Status::Confirmado);
            assert_ne!(atualizado.atualizado_em, atualizado.criado_em);

            let lista = storage_teste.listar().await.unwrap();
            assert!(lista.iter().any(|c| c.codigo == codigo_teste));

            assert!(storage_teste.excluir(&codigo_teste).await.unwrap());
            assert!(!storage_teste.excluir(&codigo_teste).await.unwrap());
            assert!(storage_teste.buscar(&codigo_teste).await.unwrap().is_none());
        })
        .await;

        let _ = storage.excluir(&codigo).await;
        if let Err(err) = resultado {
            std::panic::resume_unwind(err.into_panic());
        }
    }
}
