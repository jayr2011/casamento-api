create table public.convites (
  id bigint generated always as identity primary key,
  codigo text not null unique,
  nome text not null,
  status text not null default 'pendente' check (status in ('pendente', 'confirmado', 'recusado')),
  whatsapp text,
  email text,
  restricao_alimentar text,
  mensagem text,
  criado_em timestamptz not null default now(),
  atualizado_em timestamptz not null default now()
);

create index idx_convites_nome on public.convites (nome);

alter table public.convites enable row level security;

revoke all on table public.convites from anon, authenticated;
