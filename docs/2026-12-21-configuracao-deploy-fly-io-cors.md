# Configuração de deploy no Fly.io e CORS por variável de ambiente

**Data:** 2026-12-21

## Resumo

Foram adicionados os arquivos necessários para containerização e deploy da `casamento-api` no Fly.io (`Dockerfile`, `.dockerignore` e `fly.toml`), além de tornar o CORS configurável via variável de ambiente `ALLOWED_ORIGINS` (com validação estrita, headers explícitos `Authorization`/`Content-Type`, origens `https://jairmeme.com.br` e `https://www.jairmeme.com.br` em produção e fallback para `http://localhost:3000` e `http://localhost:3001` em desenvolvimento) e implementar graceful shutdown completo (`SIGTERM`/`SIGINT` + fechamento limpo do `PgPool`).

## Motivo

O projeto não possuía `Dockerfile`, `.dockerignore` nem `fly.toml`, tinha o `rust-toolchain.toml` fixado para `stable-x86_64-pc-windows-gnu` (incompatível com build Linux no Docker) e mantinha o CORS restrito a `localhost` com `.allow_headers(Any)` (que pela spec Fetch não autoriza o header `Authorization` em chamadas cross-origin do navegador). O graceful shutdown com fechamento do pool garante encerramento limpo das conexões HTTP e Postgres durante deploys e auto-stop do Fly.io.

## Arquivos alterados/criados

- `src/lib.rs` — adiciona `DEFAULT_ALLOWED_ORIGINS`, `parse_allowed_origins` (valida via `http::Uri`: esquema `http`/`https`, host válido sem userinfo, sem caminho/query/fragmento/barra final, sem maiúsculas e rejeita `*`) e `build_app_com_origens`; substitui `.allow_headers(Any)` por `[AUTHORIZATION, CONTENT_TYPE]`.
- `src/storage.rs` — adiciona `PostgresStorage::fechar` (`self.pool.close().await`) para encerramento limpo das conexões com o Supabase/Supavisor.
- `src/main.rs` — lê `ALLOWED_ORIGINS` (com fallback para `DEFAULT_ALLOWED_ORIGINS`), registra as origens CORS carregadas no startup, corrige log de bind para `http://{endereco}`, adiciona `with_graceful_shutdown` (`Ctrl+C` e `SIGTERM`) e fecha o `PgPool` ao encerrar.
- `tests/api.rs` — adiciona testes unitários de `parse_allowed_origins` (origens válidas e 12 casos inválidos, incluindo `*`, sem esquema, com path/query/fragmento/userinfo e maiúsculas) e testes de integração de CORS (fallback `localhost`, `https://jairmeme.com.br`, `https://www.jairmeme.com.br`, preflight com `Authorization`/`Content-Type` e bloqueio de origem não autorizada).
- `Dockerfile` — build multi-stage em Debian 13 (`rust:1.100-slim-trixie` → `debian:trixie-slim`) com cache de dependências usando `cargo clean -p casamento-api --release --locked` e `touch src/lib.rs src/main.rs` (compatível com o layout de build do Cargo 1.100), `pkg-config`/`libssl-dev` no builder e `libssl3t64`/`ca-certificates` no runtime (suporte a `tls-native-tls`), rodando com usuário não-root `appuser`.
- `.dockerignore` — exclui `target`, `.git`, `.env*`, `docs`, `.agents`, `AGENTS.md`, `README.md`, `fly.toml`, `tests`, `supabase`, `rust-toolchain.toml` e `.cargo`.
- `fly.toml` — configuração inicial do Fly.io (`app = "casamento-api"`, `primary_region = "gru"`, `kill_signal = "SIGTERM"`, `kill_timeout = "10s"`, `PORT = "8080"`, `ALLOWED_ORIGINS = "https://jairmeme.com.br,https://www.jairmeme.com.br"`, `force_https = true`, `auto_stop_machines = "stop"`, `auto_start_machines = true`, `min_machines_running = 0`, check HTTP em `GET /health` com `grace_period = "15s"` e VM `shared` 1 CPU / `512mb`).
- `.env.example` — documenta a variável opcional `ALLOWED_ORIGINS`.
- `README.md` — documenta `ALLOWED_ORIGINS` e os comandos de deploy no Fly.io (incluindo observação sobre `--ha=false` e aspas simples no PowerShell).
- `docs/2026-12-21-configuracao-deploy-fly-io-cors.md` — este documento.

## Verificação

- `cargo test`: **18 passaram, 0 falharam, 1 ignorado** (`postgres_fluxo_completo`, executado quando `TEST_DATABASE_URL` é definido).
- `cargo build`: concluído com sucesso (`dev` profile) sem erros ou warnings.
- **Observação:** o build da imagem Docker não foi executado localmente (ambiente sem validação do container nesta etapa); ao rodar `fly deploy`, o Fly.io executará o build multi-stage Linux usando o `Dockerfile`.
