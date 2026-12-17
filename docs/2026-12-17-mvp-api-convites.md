# MVP da API de convites e confirmação de presença

**Data:** 2026-12-17

## Resumo

Criação do MVP da API REST em Rust para os convites do casamento e confirmação
individual de presença (RSVP). Cada convite é individual: um convidado, um código
único de 8 caracteres, um status (`pendente`/`confirmado`/`recusado`). O acesso do
convidado é feito apenas pelo código — sem login. Rotas administrativas são
protegidas por token em variável de ambiente.

## Motivo

O frontend (`../casamento`) já possui a página `/confirmacao-rsvp`, mas o formulário
é apenas um mock local que não persiste nada. Esta API é o backend que passará a
receber as confirmações. O modelo de confirmação individual por convidado foi
decidido em entrevista (skill grill-me): sem grupos/famílias, sem acompanhantes —
cada pessoa recebe seu próprio convite e código.

## Endpoints implementados

Públicos (acesso pelo código do convite):

- `GET /convites/{codigo}` — retorna o convite (nome, status, dados preenchidos)
- `PUT /convites/{codigo}/confirmacao` — confirma (`confirmado: true`) ou recusa
  (`confirmado: false`), com opcionais `whatsapp`, `email`, `restricao_alimentar`,
  `mensagem`. Reeditável.

Administrativos (header `Authorization: Bearer <ADMIN_TOKEN>`):

- `POST /convites` — criação em lote: `[{ "nome": "Maria Silva" }]`, retorna códigos
- `GET /convites` — lista todos os convites com status

Extras: `GET /health`. CORS liberado para `http://localhost:3000` e
`http://localhost:3001` (frontend Next.js/vinext).

## Decisão de stack: redb em vez de sqlx/SQLite

O plano original (aprovado na entrevista) era axum + sqlx + SQLite. Durante a
implementação foi descoberto que a máquina **não possui Visual Studio Build Tools
nem compilador C** — o toolchain MSVC do Rust não linka nem um hello world, e o
SQLite exige compilação de C. Como a instalação do Build Tools é pesada (vários GB,
requer admin), optou-se por:

- **Toolchain `stable-x86_64-pc-windows-gnu`** (autocontido, sem admin), fixado em
  `rust-toolchain.toml`
- **[redb](https://github.com/cberner/redb)** como banco embarcado: arquivo único,
  transacional, Rust puro — mesmo espírito do SQLite (zero infraestrutura)

A camada de storage está isolada em `src/storage.rs` (~70 linhas); migração futura
para sqlx/SQLite é simples caso o Build Tools seja instalado.

## Configuração necessária do ambiente Windows (importante)

O toolchain GNU do rustup tem um defeito conhecido
(rust-lang/rust#103939 e relacionados): o `dlltool.exe` distribuído não encontra
o assembler (`as.exe`), e o rustc não procura o dlltool na pasta self-contained.
Para o build funcionar nesta máquina foi necessário:

1. Baixar os pacotes `binutils`, `zlib`, `zstd` e `libwinpthread` do MSYS2
   (repo.msys2.org) e extrair em `C:\Users\junio\mingw-local` — **sem instalar
   nada, sem admin**
2. Copiar `as.exe` para a pasta self-contained do toolchain, ao lado do dlltool:
   ```
   cp /c/Users/junio/mingw-local/mingw64/bin/as.exe \
      ~/.rustup/toolchains/stable-x86_64-pc-windows-gnu/lib/rustlib/x86_64-pc-windows-gnu/bin/self-contained/
   ```
3. `.cargo/config.toml` do projeto aponta `-C dlltool=<caminho do dlltool do rustup>`

Observação: o dlltool do MSYS2 2.47 **segfaulta** nesta máquina — usar apenas o
dlltool do rustup (2.44) com o `as.exe` copiado ao lado. Se o toolchain for
reinstalado/atualizado, repetir o passo 2 e ajustar o caminho no `.cargo/config.toml`.

## Arquivos alterados/criados

- `Cargo.toml`, `Cargo.lock` — dependências: axum, tokio, serde, tower-http, redb,
  rand, chrono, dotenvy, tracing
- `rust-toolchain.toml` — fixa `stable-x86_64-pc-windows-gnu`
- `.cargo/config.toml` — workaround do dlltool (ver acima)
- `src/main.rs` — bootstrap: env, logging, bind do servidor
- `src/lib.rs` — montagem do router, estado, CORS
- `src/model.rs` — `Convite`, `Status`, `NovoConvite`, `Confirmacao`
- `src/storage.rs` — camada de persistência redb
- `src/handlers.rs` — handlers dos endpoints + extractor `AdminAuth`
- `src/codigo.rs` — geração do código de 8 caracteres sem caracteres ambíguos
- `src/erro.rs` — `ApiError` com respostas JSON em português
- `tests/api.rs` — 10 testes de integração (auth, CRUD, reedição, validações)
- `.env.example` — `ADMIN_TOKEN`, `PORT`, `DATABASE_PATH`
- `README.md` — instruções de uso
- `.gitignore` — `.env`, `*.redb`

## Verificação

- `cargo test`: 12 testes passando (integração + unitário)
- Smoke test manual com curl: criação em lote, consulta pública, confirmação com
  dados, recusa, reedição, lista admin, 404 e 401 — todos corretos, incluindo UTF-8
  (nomes com acentos)
