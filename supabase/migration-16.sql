-- =====================================================================
-- MIGRATION 16 (site 4.3) : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (à lancer APRÈS la migration 15)
--  · Avertissements : encadrés colorés (jaune / rouge / violet) affichés sur le site
--    entier (page d'accueil) ou sur une application (présentation + dernière version),
--    pour une durée définie, gérés depuis Admin > Avertissements
-- =====================================================================
create table if not exists public.site_warnings (
  id uuid primary key default gen_random_uuid(),
  scope text not null default 'site',            -- 'site' ou le slug d'une application
  title text not null default '',
  description text not null default '',
  level text not null default 'medium' check (level in ('medium', 'high', 'special')),
  starts_at timestamptz not null default now(),
  ends_at timestamptz not null,
  created_by uuid references auth.users (id) on delete set null,
  created_at timestamptz not null default now()
);
create index if not exists site_warnings_scope_idx on public.site_warnings (scope, ends_at);
alter table public.site_warnings enable row level security;

drop policy if exists "site_warnings lecture publique" on public.site_warnings;
create policy "site_warnings lecture publique" on public.site_warnings for select to anon, authenticated using (true);

drop policy if exists "site_warnings admin ecriture" on public.site_warnings;
create policy "site_warnings admin ecriture" on public.site_warnings for all to authenticated
  using (public.is_admin()) with check (public.is_admin());

grant select on public.site_warnings to anon, authenticated;
grant insert, update, delete on public.site_warnings to authenticated;

