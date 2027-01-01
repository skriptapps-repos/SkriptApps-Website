-- 4.11 : historique des téléchargements. GitHub ne donne que des totaux : le site relève ces totaux
-- toutes les 2 heures et garde les différences. Réservé au serveur (clé service_role).
create table if not exists public.download_files (
  url text primary key, repo text not null, count bigint not null, seen_at timestamptz not null default now());
create table if not exists public.download_events (
  id bigint generated always as identity primary key, at timestamptz not null,
  app text not null, os text not null, kind text not null, n bigint not null);
create index if not exists download_events_at on public.download_events (at);
alter table public.download_files enable row level security;
alter table public.download_events enable row level security;
revoke all on public.download_files, public.download_events from anon, authenticated;

create or replace function public.record_downloads(items jsonb) returns void
language plpgsql security definer set search_path = public as $$
declare known text[];
begin
  -- deux relevés en même temps compteraient deux fois les mêmes téléchargements
  perform pg_advisory_xact_lock(hashtext('record_downloads'));
  select coalesce(array_agg(distinct repo), '{}') into known from download_files;
  insert into download_events (at, app, os, kind, n)
  select now() - interval '1 minute', x.app, x.os, x.kind, x.d from (
    select i.app, i.os, i.kind, case
      -- fichier jamais vu : nouveau dans un dépôt suivi (compté), ou premier relevé du dépôt (point de départ)
      when f.url is null then case when i.repo = any(known) then i.count else 0 end
      when i.count >= f.count then i.count - f.count
      -- fichier remplacé sous le même nom : son compteur est reparti de zéro
      else i.count end as d
    from jsonb_to_recordset(items) as i(url text, repo text, app text, os text, kind text, count bigint)
    left join download_files f on f.url = i.url) x
  where x.d > 0;
  insert into download_files (url, repo, count)
  select i.url, i.repo, i.count from jsonb_to_recordset(items) as i(url text, repo text, count bigint)
  on conflict (url) do update set count = excluded.count, seen_at = now();
  delete from download_events where at < now() - interval '400 days';
end $$;

-- une seule valeur JSON : pas de limite de 1000 lignes
create or replace function public.download_series(since timestamptz) returns jsonb
language sql stable security definer set search_path = public as $$
  select coalesce(jsonb_agg(to_jsonb(x)), '[]'::jsonb) from (
    select date_trunc('hour', at) as h, app, os, kind, sum(n)::bigint as n
    from download_events where at >= since group by 1, 2, 3, 4) x
$$;

revoke all on function public.record_downloads(jsonb), public.download_series(timestamptz) from public, anon, authenticated;
grant execute on function public.record_downloads(jsonb), public.download_series(timestamptz) to service_role;
