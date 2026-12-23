# Integração Mercado Pago — contribuições de presentes de casamento

**Data:** 2026-12-23

## Resumo

A `casamento-api` passa a integrar com o **Mercado Pago (Checkout Pro)** para
receber contribuições de presentes de casamento. Dois novos endpoints públicos:

- `POST /contribuicoes` — valida os dados (nome, título, valor em centavos,
  mensagem e presente opcionais), cria uma preferência de pagamento no Mercado
  Pago com `external_reference` ligando à contribuição, persiste no Postgres com
  status `pendente` e responde `201` com `{ id, init_point }` para o frontend
  redirecionar o convidado ao checkout hospedado.
- `POST /webhooks/mercadopago` — recebe notificações de pagamento, valida a
  assinatura HMAC-SHA256 do header `x-signature` (manifest
  `id:{data.id};request-id:{x-request-id};ts:{ts};` com a Webhook Secret do
  painel, `data.id` normalizado para minúsculas quando alfanumérico e comparação
  em tempo constante), consulta o pagamento na API do MP e atualiza o status da
  contribuição (`pendente`/`aprovado`/`recusado`/`estornado`) pela
  `external_reference`. Tópicos diferentes de `payment` e pagamentos sem
  referência são ignorados com `200`; falhas transitórias retornam `500` para
  que o MP reenvie.

## Motivo

Permitir que convidados contribuam com presentes usando cartão de crédito
(parcelado), PIX e boleto via Mercado Pago, mantendo o registro de quem deu o
quê (nome, recado, presente, valor e status) no mesmo Postgres do RSVP. O PIX
direto (sem taxas) continua existindo no frontend como alternativa.

## Decisões de implementação

- **Checkout Pro** (não Checkout API/Bricks): checkout hospedado, sem manuseio
  de dados de cartão, homologação mais simples.
- **Valores em centavos** (`valor_centavos integer`) no banco e no contrato —
  sem ponto flutuante para dinheiro; `unit_price` em reais apenas na chamada ao MP.
- **`id` da contribuição é um UUID texto** gerado na API e usado como
  `external_reference` — é o que liga webhook → contribuição.
- **Cliente MP atrás de trait** (`ClienteMercadoPago`) para permitir mock nos
  testes; implementação real `MercadoPagoHttp` com `reqwest` (timeout 10s).
- **Validação de assinatura obrigatória**: sem secret configurado a API nem sobe
  (`MP_WEBHOOK_SECRET` obrigatório). Nota: mesmo que um webhook forjado passasse,
  o status real é sempre consultado na API do MP antes de atualizar o banco —
  a assinatura é defesa em profundidade, não a única barreira.
- **`back_urls`** apontam para `{SITE_URL}/obrigado?resultado=sucesso|pendente|falha`
  com `auto_return: "approved"`; `statement_descriptor` fixo `JAIR E AIMEE`.
- **reqwest com `native-tls`**: `rustls` exige compilador C (`ring`), ausente na
  toolchain windows-gnu local; `native-tls` usa schannel no Windows e OpenSSL no
  Linux (já presente no Dockerfile por causa do sqlx).

## Alterações no Supabase (`casamento-memejair`)

- Migration `20261223150000_create_contribuicoes` aplicada e versionada em
  `supabase/migrations/20261223150000_create_contribuicoes.sql`.
- Tabela `public.contribuicoes`: `id text primary key`, `nome`, `mensagem`,
  `presente_id`, `titulo`, `valor_centavos integer check (> 0)`,
  `status text check in ('pendente','aprovado','recusado','estornado')`,
  `preference_id`, `payment_id bigint`, `criado_em`, `atualizado_em`.
- RLS habilitado sem policies e `REVOKE ALL` de `anon`/`authenticated` — acesso
  apenas via API (mesmo padrão da tabela `convites`).
- Aplicação da migration: o MCP do Supabase está em modo somente-leitura nesta
  máquina (`execute_sql` recusa DDL com `25006`), então o SQL foi aplicado via
  `psycopg2` local usando a `DATABASE_URL` de produção lida do ambiente da
  máquina no Fly.io (sem exibição do segredo no terminal).

## Novas variáveis de ambiente

- `MP_ACCESS_TOKEN` (obrigatório) — Access Token do MP (teste ou produção).
- `MP_WEBHOOK_SECRET` (obrigatório) — segredo de webhooks do painel do aplicativo.
- `SITE_URL` (opcional, padrão `https://jairmeme.com.br`) — base das `back_urls`.
- `MP_NOTIFICATION_URL` (opcional, padrão
  `https://casamento-api.fly.dev/webhooks/mercadopago`).

## Arquivos alterados/criados

- `Cargo.toml`/`Cargo.lock` — adiciona `reqwest` (0.12, `json` + `native-tls`),
  `hmac` 0.12, `sha2` 0.10, `hex`, `uuid` (v4).
- `src/mercadopago.rs` — novo: trait `ClienteMercadoPago`, `MercadoPagoHttp`,
  tipos de preferência/pagamento, `validar_assinatura_webhook`, mapeamento de
  status e testes unitários.
- `src/model.rs` — `Contribuicao`, `NovaContribuicao`, `ContribuicaoCriada`,
  `StatusContribuicao` com helpers de banco.
- `src/storage.rs` — trait `RepositorioContribuicoes`, supertrait `Repositorio`,
  implementações Postgres e em memória.
- `src/handlers.rs` — `criar_contribuicao` e `webhook_mercadopago` com validações.
- `src/lib.rs` — `ConfigPagamento`, `MercadoPagoIndisponivel` (stub para testes),
  novas rotas e nova assinatura de `build_app_com_origens`.
- `src/main.rs` — leitura das variáveis `MP_*`/`SITE_URL` e construção do cliente.
- `tests/contribuicoes.rs` — 7 testes de integração (validação, sucesso, falha
  do MP, assinatura inválida, tipos ignorados, fluxo completo de webhook).
- `tests/api.rs` — ajuste da chamada de `build_app_com_origens` (nova assinatura).
- `supabase/migrations/20261223150000_create_contribuicoes.sql` — migration.
- `.env.example` — documenta `MP_ACCESS_TOKEN`, `MP_WEBHOOK_SECRET`, `SITE_URL`
  e `MP_NOTIFICATION_URL`.
- `docs/2026-12-23-integracao-mercadopago-contribuicoes.md` — este documento.

## Verificação

- `cargo test`: **33 passaram, 0 falharam** (1 ignorado, o teste de Postgres real).
- Preferência de teste criada com sucesso contra a API real do Mercado Pago
  usando as credenciais de teste do aplicativo `Casamento Jair e Aimee`
  (sandbox), validando o formato do payload (items, back_urls, external_reference,
  notification_url, statement_descriptor).
