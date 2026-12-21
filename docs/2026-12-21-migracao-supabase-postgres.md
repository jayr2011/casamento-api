# Migração da persistência de redb para Supabase Postgres

**Data:** 2026-12-21

## Resumo

A camada de persistência da `casamento-api` foi migrada do banco embarcado `redb` para **Supabase Postgres** usando `sqlx` (`0.9.1`, `tls-native-tls`, queries em runtime e `statement_cache_capacity(0)` para compatibilidade com o Transaction Pooler do Supavisor na porta `6543`).

O contrato HTTP/JSON (`/health`, `POST /convites`, `GET /convites`, `GET /convites/{codigo}`, `PUT /convites/{codigo}/confirmacao`) e a autenticação administrativa via `ADMIN_TOKEN` foram mantidos intactos.

A camada de storage foi abstraída no trait `RepositorioConvites`:
- `PostgresStorage` (`sqlx::PgPool`, `max_connections(5)`) usado em produção;
- `MemoryStorage` (`Arc<RwLock<HashMap<String, Convite>>>`) usado nos testes padrão (`cargo test`);
- Teste `#[ignore]` (`postgres_fluxo_completo`) para validar contra Postgres real quando `TEST_DATABASE_URL` estiver definido.

## Motivo

Persistir convites e confirmações de presença no banco Postgres gerenciado do projeto Supabase `casamento-memejair`, removendo a dependência de arquivo local `casamento.redb` e aproveitando integridade relacional (`UNIQUE`, `CHECK`, transações atômicas em lote) e segurança nativa do Postgres.

## Alterações no Supabase (`casamento-memejair` / `kteasxmauipqfossqfoq`)

- Migration `20261221183655_create_convites` aplicada via MCP e versionada em `supabase/migrations/20261221183655_create_convites.sql`.
- Tabela `public.convites`:
  - `id bigint generated always as identity primary key` (interno, não exposto no JSON);
  - `codigo text not null unique` (garante códigos únicos via `ON CONFLICT (codigo) DO NOTHING`);
  - `nome text not null`;
  - `status text not null default 'pendente' check (status in ('pendente', 'confirmado', 'recusado'))`;
  - `whatsapp`, `email`, `restricao_alimentar`, `mensagem` (`text`, opcionais);
  - `criado_em`, `atualizado_em` (`timestamptz not null default now()`).
- Índice `idx_convites_nome` em `public.convites (nome)` para suportar a listagem ordenada.
- Segurança: `ALTER TABLE public.convites ENABLE ROW LEVEL SECURITY` sem policies públicas e `REVOKE ALL ON TABLE public.convites FROM anon, authenticated`. Apenas `postgres` e `service_role` possuem privilégios na tabela (zero exposição via Data API).
- Validações executadas no Supabase:
  - `list_tables` confirmou schema, PK, constraint `unique`, `check` de `status` e `rls_enabled: true`.
  - Smoke test SQL (`INSERT ... ON CONFLICT DO NOTHING`, `UPDATE ... RETURNING`, `SELECT ... ORDER BY nome ASC`) executado dentro de `BEGIN ... ROLLBACK`, deixando `0` registros na tabela.
  - Consulta em `information_schema.role_table_grants` confirmou grants apenas para `postgres` e `service_role`.
  - `get_advisors`: `performance` com `0` lints; `security` apenas com o `INFO` esperado `rls_enabled_no_policy` (tabela intencionalmente bloqueada para `anon`/`authenticated`).

## Arquivos alterados/criados

- `Cargo.toml`, `Cargo.lock` — remove `redb` e `tempfile`; adiciona `sqlx` (`runtime-tokio`, `postgres`, `tls-native-tls`, `chrono`, `derive`) e `async-trait`.
- `src/model.rs` — adiciona helpers `Status::as_str` e `Status::from_db`.
- `src/storage.rs` — reescrito com trait `RepositorioConvites`, `PostgresStorage`, `MemoryStorage`, `AtualizacaoConfirmacao`, teste unitário e teste `#[ignore]` contra Postgres.
- `src/erro.rs` — remove conversões `From<redb::*>`.
- `src/lib.rs` — `AppState` e `build_app` passam a usar `Arc<dyn RepositorioConvites>`.
- `src/handlers.rs` — handlers assíncronos sobre `RepositorioConvites`, validação completa do lote antes de chamar `criar_lote` e atualização atômica via `atualizar_confirmacao`.
- `src/main.rs` — exige `DATABASE_URL` (em vez de `DATABASE_PATH`) e conecta ao Supabase Postgres no startup.
- `tests/api.rs` — migrado para `MemoryStorage` + novo teste garantindo atomicidade na validação de lote (`POST /convites` com nome inválido não grava itens anteriores).
- `.env.example` — template com `ADMIN_TOKEN`, `DATABASE_URL` (Supavisor Transaction Pooler `:6543`) e `PORT`.
- `README.md` — atualizado para configuração, testes e modelo de dados no Supabase Postgres.
- `supabase/migrations/20261221183655_create_convites.sql` — SQL versionado da migration aplicada no Supabase.
- `docs/2026-12-21-migracao-supabase-postgres.md` — este documento.

## Verificação

- `cargo test`: **14 passaram, 0 falharam, 1 ignorado** (`postgres_fluxo_completo`, executado quando `TEST_DATABASE_URL` é definido).
- `cargo build`: concluído com sucesso (`dev` profile) sem erros ou warnings.
- **Nota de ambiente (Windows GNU):** ao compilar/testar no PowerShell com o toolchain `stable-x86_64-pc-windows-gnu`, o `as.exe` copiado para `self-contained` depende de `libz-1.dll`/`libzstd.dll` (`C:\Users\junio\mingw-local\mingw64\bin`) e `libintl-8.dll` (`C:\Program Files\Git\ucrt64\bin`). Adicione ambos ao `PATH` da sessão se o `dlltool` retornar `status 53`.
