# Minimização de dados nas respostas públicas e atualização parcial na confirmação

**Data:** 2026-12-22

## Resumo

As rotas públicas (`GET /convites/{codigo}` e `PUT /convites/{codigo}/confirmacao`)
deixaram de expor os campos pessoais `whatsapp`, `email`, `restricao_alimentar` e
`mensagem`. Passaram a responder com o novo tipo `ConvitePublico` (apenas `codigo`,
`nome`, `status`, `criado_em` e `atualizado_em`). As rotas administrativas
(`POST /convites`, `GET /convites`) continuam retornando o `Convite` completo para
gestão dos convidados.

O `PUT /convites/{codigo}/confirmacao` passou a tratar o corpo como atualização
parcial: campos opcionais **omitidos preservam** o valor salvo, texto preenchido
**atualiza** e `null` ou texto vazio **limpa** o campo. Antes, omitir os campos
gravava `NULL` no banco, apagando dados já preenchidos — o que impedia o frontend
de enviar apenas `{ "confirmado": true }`.

## Motivo

Correção de um finding de minimização de dados (CWE-359): a confirmação de
presença só precisa de `confirmado: true`, mas o frontend era obrigado a reenviar
WhatsApp, e-mail, restrição alimentar e mensagem para não perdê-los, ampliando a
exposição desses dados no navegador e na rede. Com a atualização parcial na API e
a minimização das respostas públicas, o frontend passa a enviar e receber somente
o estritamente necessário.

## Implementação

- `src/model.rs` — novo `ConvitePublico` (serializa só os campos públicos,
  `From<Convite>`); `Confirmacao` passa a usar `Option<Option<String>>` com
  desserializador customizado (`deserializar_opcao_dupla`) para distinguir campo
  omitido (`None`) de campo enviado como `null`/vazio (`Some(None)`); novo helper
  `normalizar_campo_opcional` que preserva a distinção ao normalizar.
- `src/handlers.rs` — `obter_convite` e `confirmar_presenca` retornam
  `Json<ConvitePublico>`; rotas administrativas continuam com `Json<Convite>`.
- `src/storage.rs` — `AtualizacaoConfirmacao` usa `Option<Option<String>>`; o
  `UPDATE` do Postgres usa `CASE WHEN $n THEN $valor ELSE <coluna> END` por campo,
  atualizando apenas o que foi enviado; `MemoryStorage` aplica a mesma semântica
  com `if let Some`.
- `tests/api.rs` — novos testes: resposta pública sem campos pessoais na consulta
  e na confirmação, preservação dos dados ao confirmar só com
  `{ "confirmado": true }`, limpeza explícita com `null`/vazio e manutenção dos
  campos na listagem administrativa; helpers `req_confirmacao`,
  `convite_no_admin` e `assert_sem_campos_pessoais`.
- `README.md` — documenta a minimização das rotas públicas e a semântica de
  atualização parcial do body da confirmação.
- `docs/2026-12-22-minimizacao-dados-respostas-publicas.md` — este documento.

## Verificação

- `cargo test`: **21 passaram, 0 falharam, 1 ignorado** (`postgres_fluxo_completo`,
  que exige `TEST_DATABASE_URL`, não disponível nesta máquina — sem `.env` local).
- O teste ignorado foi atualizado para exercitar a nova semântica (preservação e
  limpeza) quando executado contra Postgres real.
- Código novo formatado conforme `rustfmt`; os 3 trechos divergentes restantes em
  `tests/api.rs` são pré-existentes em `HEAD` e foram mantidos fora do escopo.

## Observação de deploy

Esta mudança deve ser publicada **antes** (ou junto) do deploy do frontend que
envia apenas `{ "confirmado": true }`. Com a API antiga, esse corpo apagaria os
dados opcionais; com a API nova, eles são preservados.
