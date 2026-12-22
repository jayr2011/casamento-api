# Remoção dos campos opcionais de dados pessoais dos convites

**Data:** 2026-12-22

## Resumo

Os campos `whatsapp`, `email`, `restricao_alimentar` e `mensagem` foram removidos
por completo da `casamento-api`: schema do banco (migration com `DROP COLUMN`),
modelo de dados, queries, handlers e testes. O convite passa a ser apenas
`codigo`, `nome`, `status`, `criado_em` e `atualizado_em`, e o body do
`PUT /convites/{codigo}/confirmacao` é somente `{ "confirmado": true }` — campos
desconhecidos no JSON são ignorados (compatibilidade com clientes antigos que
ainda enviem os campos antigos).

Esta mudança **substitui** a maior parte do mecanismo criado horas antes em
`docs/2026-12-22-minimizacao-dados-respostas-publicas.md` (atualização parcial
com `Option<Option<String>>` e `ConvitePublico`): sem colunas opcionais, não há
o que preservar, limpar ou minimizar — a garantia de privacidade passa a ser
estrutural. Não se vaza o que não se armazena.

## Motivo

Decisão de produto registrada em entrevista: os campos nunca tiveram interface de
preenchimento no frontend e não terão uso — os noivos já possuem os contatos dos
convidados (os convites são distribuídos pessoalmente) e a restrição alimentar
será levantada por outros meios. Manter colunas de dados pessoais sem uso é
coleta redundante, contrária ao princípio de minimização de dados (CWE-359) que
originou a correção anterior.

## Arquivos alterados

- `src/model.rs` — `Convite` sem os 4 campos; `Confirmacao` reduzida a
  `confirmado`; removidos `ConvitePublico`, `deserializar_opcao_dupla`,
  `normalizar_texto` e `normalizar_campo_opcional`.
- `src/handlers.rs` — rotas públicas voltam a responder `Json<Convite>`;
  confirmação passa só o `Status` ao storage (sem montar struct de atualização).
- `src/storage.rs` — removida a struct `AtualizacaoConfirmacao`; trait passa a
  receber `status: Status`; `UPDATE` simplificado para
  `SET status = $2, atualizado_em = $3`; `SELECT`/`INSERT`/`RETURNING` sem as
  colunas; `MemoryStorage` e testes ajustados.
- `tests/api.rs` — removidos os testes de minimização/preservação/limpeza (sem
  objeto) e os helpers associados; novo teste garantindo que campos
  desconhecidos no body são aceitos e ignorados (compatibilidade com frontend
  antigo durante o rollout); `convidado_confirma_presenca` simplificado.
- `supabase/migrations/20261222190000_drop_campos_opcionais_convites.sql` —
  `ALTER TABLE ... DROP COLUMN IF EXISTS` das 4 colunas.
- `README.md` — endpoints, body da confirmação e modelo de dados atualizados.
- `docs/2026-12-22-remocao-campos-opcionais.md` — este documento.

## Verificação

- `cargo test`: **18 passaram, 0 falharam, 1 ignorado** (`postgres_fluxo_completo`,
  requer `TEST_DATABASE_URL`).
- `cargo build`: concluído sem warnings.
- `cargo fmt --check`: código novo formatado; os únicos trechos divergentes são
  os 3 pré-existentes dos testes de CORS (fora do escopo).

## Aplicação da migration em produção

**Pendente no momento do commit**: o MCP do Supabase estava indisponível nesta
máquina. Antes de aplicar, verificar que não há dados a perder:

```sql
SELECT count(*) FILTER (WHERE whatsapp IS NOT NULL OR email IS NOT NULL
  OR restricao_alimentar IS NOT NULL OR mensagem IS NOT NULL) AS com_dados
FROM public.convites;
```

Se `com_dados = 0`, aplicar a migration versionada. A ordem é indiferente: a API
nova não referencia mais as colunas, então funciona antes e depois do `DROP`.
