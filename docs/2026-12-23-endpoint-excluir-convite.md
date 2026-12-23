# Endpoint de exclusão de convites (`DELETE /convites/{codigo}`)

**Data:** 2026-12-23

## Resumo

Adicionado o endpoint administrativo `DELETE /convites/{codigo}` para excluir
convites. Retorna `204 No Content` quando o convite existia e foi excluído, ou
`404` se o código não existe. Exige o header `Authorization: Bearer <ADMIN_TOKEN>`,
como os demais endpoints administrativos.

A exclusão é permanente (hard delete): o modelo de dados não guarda nenhuma
informação pessoal além do nome, então não há necessidade de soft delete nem de
auditoria — o caso de uso é corrigir erros de digitação e remover duplicatas na
criação dos convites.

## Motivo

A nova página de administração do frontend (`/admin` no projeto `casamento`)
precisa permitir excluir convites criados por engano. Sem este endpoint, a única
forma de correção seria acessar o banco manualmente.

## Arquivos alterados

- `src/storage.rs` — novo método `excluir` na trait `RepositorioConvites`
  (retorna `true` se algo foi removido), implementado no `PostgresStorage`
  (`DELETE` + `rows_affected`) e no `MemoryStorage` (`HashMap::remove`). O
  helper `remover_por_codigo` (usado apenas na limpeza do teste de integração)
  foi removido por redundância — o teste passa a usar o método da trait, que
  também passa a ser exercitado no fluxo completo do Postgres.
- `src/handlers.rs` — novo handler `excluir_convite` com `AdminAuth`.
- `src/lib.rs` — rota `DELETE /convites/{codigo}` registrada; método `DELETE`
  adicionado ao CORS (necessário para o preflight do navegador na página admin).
- `tests/api.rs` — três novos testes: exclusão sem token retorna `401`;
  exclusão remove o convite da listagem e da consulta pública; exclusão de
  código inexistente retorna `404`.
- `README.md` — tabela de endpoints administrativos atualizada.
- `docs/2026-12-23-endpoint-excluir-convite.md` — este documento.

## Verificação

- `cargo test`: **21 passaram, 0 falharam, 1 ignorado** (`postgres_fluxo_completo`,
  requer `TEST_DATABASE_URL`).

## Observação de deploy

Nenhuma migration é necessária (sem mudança de schema). Basta publicar a nova
versão no Fly.io (`fly deploy`) para o endpoint ficar disponível em produção.
