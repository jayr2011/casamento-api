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
| `GET` | `/convites/{codigo}` | Retorna o convite: código, nome, status, `criado_em` e `atualizado_em` |
| `PUT` | `/convites/{codigo}/confirmacao` | Confirma ou recusa presença (reeditável) |

Body da confirmação:

```json
{
  "confirmado": true
}
```

`confirmado` é o único campo do body: `true` grava status `confirmado`,
`false` grava `recusado`. Campos desconhecidos no JSON são ignorados.

### Pagamentos (Mercado Pago)

| Método | Rota | Descrição |
|---|---|---|
| `POST` | `/contribuicoes` | Cria contribuição de presente e preferência no MP → retorna `{ id, init_point }` |
| `POST` | `/webhooks/mercadopago` | Recebe notificações do MP, valida assinatura HMAC e atualiza o status da contribuição |

Body da contribuição:

```json
{
  "nome": "Maria Silva",
  "mensagem": "Felicidades ao casal!",
  "presente_id": "geladeira",
  "titulo": "Presente: Geladeira",
  "valor_centavos": 15000
}
```

`mensagem` e `presente_id` são opcionais; `valor_centavos` é o valor em centavos
(mínimo `100`). O convidado é redirecionado pelo frontend ao `init_point`
(Checkout Pro) e, após pagar, retorna ao site pelas `back_urls`. Os status
possíveis são `pendente`, `aprovado`, `recusado` e `estornado`, atualizados via
webhook validado pela assinatura `x-signature` (ver
`docs/2026-12-23-integracao-mercadopago-contribuicoes.md`).

### Administrativos (header `Authorization: Bearer <ADMIN_TOKEN>`)

| Método | Rota | Descrição |
|---|---|---|
| `POST` | `/convites` | Cria convites em lote: `[{ "nome": "Maria Silva" }]` → retorna os códigos gerados |
| `GET` | `/convites` | Lista todos os convites com status |
| `DELETE` | `/convites/{codigo}` | Exclui um convite: retorna `204 No Content`, ou `404` se inexistente |

### Saúde

| Método | Rota | Descrição |
|---|---|---|
| `GET` | `/health` | Retorna `ok` |

## Modelo de dados

Cada convite contém apenas: `codigo` (8 caracteres, sem caracteres ambíguos), `nome` (fixo,
definido na criação), `status` (`pendente`/`confirmado`/`recusado`), `criado_em` e `atualizado_em`.
Nenhum dado pessoal adicional é armazenado — os campos opcionais `whatsapp`, `email`,
`restricao_alimentar` e `mensagem` foram removidos do schema em 2026-12-22 por
minimização de dados (ver `docs/2026-12-22-remocao-campos-opcionais.md`).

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
fly secrets set ADMIN_TOKEN='um-token-seguro' DATABASE_URL='postgresql://...' MP_ACCESS_TOKEN='APP_USR-...' MP_WEBHOOK_SECRET='...'

# 3. Fazer deploy (use --ha=false se quiser apenas 1 máquina para custo mínimo)
fly deploy
```
