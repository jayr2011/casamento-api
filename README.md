# casamento-api

API em Rust (axum) para convites e confirmação de presença (RSVP) do casamento.
Cada convite é individual: um convidado, um código único, uma confirmação.

## Requisitos

- Rust (no Windows, toolchain `stable-x86_64-pc-windows-gnu` — não requer Visual Studio Build Tools)

## Configuração

Copie `.env.example` para `.env` e defina o token administrativo:

```
ADMIN_TOKEN=um-token-seguro
PORT=8080                # opcional, padrão 8080
DATABASE_PATH=casamento.redb   # opcional, padrão casamento.redb
```

## Rodando

```bash
cargo run
```

## Testes

```bash
cargo test
```

## Endpoints

### Públicos (acesso pelo código do convite)

| Método | Rota | Descrição |
|---|---|---|
| `GET` | `/convites/{codigo}` | Retorna o convite: nome, status e dados preenchidos |
| `PUT` | `/convites/{codigo}/confirmacao` | Confirma ou recusa presença (reeditável) |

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
`false` grava `recusado`. Campos vazios são ignorados.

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

O banco de dados é embarcado ([redb](https://github.com/cberner/redb), arquivo único,
transacional) — zero infraestrutura. A camada de storage está isolada em `src/storage.rs`
para permitir migração futura para sqlx/SQLite se desejado.

CORS liberado para `http://localhost:3000` e `http://localhost:3001` (frontend Next.js/vinext).
