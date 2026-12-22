alter table public.convites
  drop column if exists whatsapp,
  drop column if exists email,
  drop column if exists restricao_alimentar,
  drop column if exists mensagem;
