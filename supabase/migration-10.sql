-- =====================================================================
-- MIGRATION 10 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (restrictions activables du site + annonces importantes)
-- =====================================================================

-- ---------- 1. Restrictions (cases à cocher du panel admin) ----------
create table if not exists public.site_settings (
  key text primary key,
  enabled boolean not null default false,   -- true = fonctionnalité bloquée
  updated_by uuid references public.profiles(id) on delete set null,
  updated_at timestamptz not null default now()
);
insert into public.site_settings (key) values
  ('lock_ideas'), ('lock_bugs'), ('lock_signup'), ('lock_login'), ('lock_beta_dl'), ('lock_old_dl'), ('lock_all_dl')
on conflict (key) do nothing;

alter table public.site_settings enable row level security;
drop policy if exists "site_settings_select" on public.site_settings;
create policy "site_settings_select" on public.site_settings for select using (true);
drop policy if exists "site_settings_admin" on public.site_settings;
create policy "site_settings_admin" on public.site_settings for all using (public.is_admin()) with check (public.is_admin());
grant select on public.site_settings to anon, authenticated;
grant insert, update, delete on public.site_settings to authenticated;

create or replace function public.is_locked(k text)
returns boolean language sql stable security definer set search_path = public
as $$ select coalesce((select enabled from public.site_settings where key = k), false); $$;
grant execute on function public.is_locked(text) to anon, authenticated;

-- blocages appliqués aussi côté base
drop policy if exists "bugs_insert" on public.bug_reports;
create policy "bugs_insert" on public.bug_reports for insert
  with check ((user_id is null or user_id = auth.uid()) and (channel = 'stable' or public.is_beta_or_admin()) and not public.is_locked('lock_bugs'));

drop policy if exists "features_insert" on public.feature_requests;
create policy "features_insert" on public.feature_requests for insert
  with check (auth.uid() is not null and user_id = auth.uid() and not public.is_banned() and not public.is_locked('lock_ideas'));

-- inscriptions fermées : le profil ne peut plus être créé
create or replace function public.handle_new_user()
returns trigger
language plpgsql security definer set search_path = public
as $$
declare
  base text := coalesce(nullif(trim(new.raw_user_meta_data ->> 'username'), ''), split_part(new.email, '@', 1));
  candidate text := base;
begin
  if public.is_locked('lock_signup') then
    raise exception 'Les inscriptions sont temporairement fermées.';
  end if;
  while exists (select 1 from public.profiles where lower(username) = lower(candidate)) loop
    candidate := left(base, 18) || '_' || substr(md5(random()::text), 1, 4);
  end loop;
  insert into public.profiles (id, email, username) values (new.id, new.email, candidate);
  return new;
end;
$$;

-- ---------- 2. Annonces ----------
create table if not exists public.announcements (
  id uuid primary key default gen_random_uuid(),
  title text not null default '',
  message text not null,
  level text not null default 'low' check (level in ('low', 'medium', 'high')),
  starts_at timestamptz not null default now(),
  ends_at timestamptz not null,
  created_by uuid references public.profiles(id) on delete set null,
  created_at timestamptz not null default now()
);
alter table public.announcements enable row level security;
drop policy if exists "announcements_select" on public.announcements;
create policy "announcements_select" on public.announcements for select
  using ((starts_at <= now() and ends_at > now()) or public.is_admin());
drop policy if exists "announcements_admin" on public.announcements;
create policy "announcements_admin" on public.announcements for all using (public.is_admin()) with check (public.is_admin());
grant select on public.announcements to anon, authenticated;
grant insert, update, delete on public.announcements to authenticated;



