# casamento-api

API em Rust (axum) para convites e confirmação de presença (RSVP) do casamento.
Cada convite é individual: um convidado, um código único, uma confirmação.

## Requisitos

- Rust (no Windows, toolchain `stable-x86_64-pc-windows-gnu` — não requer Visual Studio Build Tools)
- Banco Postgres no Supabase (projeto `casamento-memejair`)

## Configuração

Copie `.env.example` para `.env`, defina o token administrativo e a connection string do Supabase:

```env
ADMIN_TOKEN=um-token-seguro
DATABASE_URL=postgresql://postgres.kteasxmauipqfossqfoq:[SUA-SENHA]@aws-0-us-west-2.pooler.supabase.com:6543/postgres?sslmode=require
PORT=8080                                                          # opcional, padrão 8080
ALLOWED_ORIGINS=http://localhost:3000,http://localhost:3001        # opcional, sem barra final
```

Para obter a `DATABASE_URL`, acesse **Supabase Dashboard → `casamento-memejair` → Connect → Connection string** e copie a URL do **Transaction Pooler** (porta `6543`, compatível com IPv4). A aplicação já desabilita o cache de prepared statements (`statement_cache_capacity(0)`) para funcionar corretamente com o Supavisor em modo transaction.

## Rodando

```bash
cargo run
```

## Testes

Os testes padrão usam `MemoryStorage` (sem depender do banco remoto):

```bash
cargo test
```

Para executar também o teste de integração opcional contra o Postgres real:

```powershell
$env:TEST_DATABASE_URL="postgresql://..."
cargo test -- --ignored
```

## Endpoints

### Públicos (acesso pelo código do convite)

| Método | Rota | Descrição |
|---|---|---|
| `GET` | `/convites/{codigo}` | Retorna apenas os dados públicos do convite: código, nome, status, `criado_em` e `atualizado_em` |
| `PUT` | `/convites/{codigo}/confirmacao` | Confirma ou recusa presença (reeditável); resposta também minimizada |

Body da confirmação:

```json
{
  "confirmado": true,
  "whatsapp": "11999998888",
  "email": "convidado@exemplo.com",
  "restricao_alimentar": "vegetariano",
  "mensagem": "Opcional"
}
```

Somente `confirmado` é obrigatório. `confirmado: true` grava status `confirmado`,
`false` grava `recusado`. Os campos opcionais seguem semântica de atualização parcial:
omitidos preservam o valor já salvo, texto preenchido atualiza e `null` ou texto
vazio limpa o campo. Por minimização de dados, as rotas públicas nunca expõem
`whatsapp`, `email`, `restricao_alimentar` ou `mensagem` — esses campos aparecem
apenas nas respostas administrativas.

### Administrativos (header `Authorization: Bearer <ADMIN_TOKEN>`)

| Método | Rota | Descrição |
|---|---|---|
| `POST` | `/convites` | Cria convites em lote: `[{ "nome": "Maria Silva" }]` → retorna os códigos gerados |
| `GET` | `/convites` | Lista todos os convites com status |

### Saúde

| Método | Rota | Descrição |
|---|---|---|
| `GET` | `/health` | Retorna `ok` |

## Modelo de dados

Cada convite contém: `codigo` (8 caracteres, sem caracteres ambíguos), `nome` (fixo,
definido na criação), `status` (`pendente`/`confirmado`/`recusado`) e os opcionais
`whatsapp`, `email`, `restricao_alimentar`, `mensagem`, além de `criado_em` e `atualizado_em`.

A persistência usa **Supabase Postgres** via `sqlx` (`tls-native-tls`, queries em runtime). A tabela `public.convites` possui:
- `id` interno (`bigint generated always as identity primary key`, não exposto no JSON);
- `codigo` com constraint `UNIQUE` (garante geração atômica sem colisões via `ON CONFLICT DO NOTHING`);
- índice em `nome` para a listagem ordenada;
- **Row Level Security (RLS) habilitado** sem policies públicas e `REVOKE ALL` para `anon`/`authenticated` — apenas a API Rust acessa a tabela diretamente.

A migration versionada fica em `supabase/migrations/`.

CORS configurável via `ALLOWED_ORIGINS` (lista separada por vírgula, sem barra final). Quando ausente, libera `http://localhost:3000` e `http://localhost:3001` para desenvolvimento local.

## Deploy no Fly.io

O projeto inclui `Dockerfile`, `.dockerignore` (ignorando `rust-toolchain.toml` e `.cargo` específicos do Windows GNU) e `fly.toml` (região `gru`, health check em `GET /health`, auto-stop e `ALLOWED_ORIGINS` para `https://jairmeme.com.br` e `https://www.jairmeme.com.br`).

```bash
# 1. Criar o app no Fly.io (use --name <outro-nome> se "casamento-api" já estiver em uso)
fly launch --no-deploy --copy-config

# 2. Definir os secrets obrigatórios
# (no PowerShell, use aspas simples se a senha contiver '$')
fly secrets set ADMIN_TOKEN='um-token-seguro' DATABASE_URL='postgresql://...'

# 3. Fazer deploy (use --ha=false se quiser apenas 1 máquina para custo mínimo)
fly deploy
```
