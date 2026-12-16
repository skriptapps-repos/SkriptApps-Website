-- =====================================================================
-- MIGRATION 15 (site 4.2) : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (à lancer APRÈS la migration 14)
--  · Versions : liens de téléchargement macOS et Linux (setup + portable)
--  · Configuration recommandée de chaque application, modifiable élément par élément
-- =====================================================================

-- ---------- 1. Liens macOS / Linux (facultatifs) ----------
-- Windows reste dans download_url (setup) et portable_url (portable), obligatoires côté site pour publier
alter table public.changelogs add column if not exists mac_url text;
alter table public.changelogs add column if not exists mac_portable_url text;
alter table public.changelogs add column if not exists linux_url text;
alter table public.changelogs add column if not exists linux_portable_url text;

-- ---------- 2. Configuration recommandée ----------
-- une ligne = un élément d'une application (field : cpu, ram, gpu, stockage, reseau, os)
-- sans ligne, le site utilise la valeur par défaut de data/apps.json
create table if not exists public.app_configs (
  app text not null,
  field text not null check (field in ('cpu', 'ram', 'gpu', 'stockage', 'reseau', 'os')),
  value text not null default '',
  updated_by uuid references auth.users (id) on delete set null,
  updated_at timestamptz not null default now(),
  primary key (app, field)
);
alter table public.app_configs enable row level security;

drop policy if exists "app_configs lecture publique" on public.app_configs;
create policy "app_configs lecture publique" on public.app_configs for select to anon, authenticated using (true);

drop policy if exists "app_configs admin ecriture" on public.app_configs;
create policy "app_configs admin ecriture" on public.app_configs for all to authenticated
  using (public.is_admin()) with check (public.is_admin());

