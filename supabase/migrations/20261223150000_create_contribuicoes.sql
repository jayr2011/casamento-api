create table public.contribuicoes (
  id text primary key,
  nome text not null,
  mensagem text,
  presente_id text,
  titulo text not null,
  valor_centavos integer not null check (valor_centavos > 0),
  status text not null default 'pendente' check (status in ('pendente', 'aprovado', 'recusado', 'estornado')),
  preference_id text,
  payment_id bigint,
  criado_em timestamptz not null default now(),
  atualizado_em timestamptz not null default now()
);

create index idx_contribuicoes_criado_em on public.contribuicoes (criado_em desc);

alter table public.contribuicoes enable row level security;

revoke all on table public.contribuicoes from anon, authenticated;
