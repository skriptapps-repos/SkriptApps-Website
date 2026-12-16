-- =====================================================================
-- Skript Draft : comptes, bêta, changelogs, actus, bugs, boîte à idées
-- À coller tel quel dans Supabase > SQL Editor > Run
-- =====================================================================

-- ---------- 1. TABLES ----------
create table if not exists public.profiles (
  id uuid primary key references auth.users(id) on delete cascade,
  email text,
  username text,
  role text not null default 'user' check (role in ('user', 'beta', 'admin')),
  beta_status text not null default 'none' check (beta_status in ('none', 'pending', 'approved', 'rejected')),
  beta_motivation text,
  beta_rejected_at timestamptz,
  windows_setup text,
  badge_title text,
  created_at timestamptz not null default now()
);

create table if not exists public.changelogs (
  id uuid primary key default gen_random_uuid(),
  version text not null,
  title text not null,
  release_type text not null default 'minor' check (release_type in ('major', 'minor', 'patch', 'hotfix', 'beta')),
  channel text not null default 'stable' check (channel in ('stable', 'beta')),
  content text,
  download_url text,
  is_published boolean not null default true,
  published_at timestamptz not null default now()
);

create table if not exists public.news (
  id uuid primary key default gen_random_uuid(),
  title text not null,
  slug text not null unique,
  summary text,
  content text,
  is_published boolean not null default true,
  published_at timestamptz not null default now()
);

create table if not exists public.bug_reports (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles(id) on delete cascade,
  title text not null,
  description text not null,
  app_version text,
  windows_version text,
  severity text not null default 'normal' check (severity in ('low', 'normal', 'critical')),
  status text not null default 'open' check (status in ('open', 'in_progress', 'resolved', 'closed')),
  channel text not null default 'stable' check (channel in ('stable', 'beta')),
  admin_note text,
  created_at timestamptz not null default now()
);

create table if not exists public.feature_requests (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles(id) on delete cascade,
  title text not null,
  description text,
  status text not null default 'under_review' check (status in ('under_review', 'planned', 'in_progress', 'completed', 'declined')),
  votes_count int not null default 0,
  created_at timestamptz not null default now()
);

create table if not exists public.feature_votes (
  user_id uuid not null references public.profiles(id) on delete cascade,
  feature_id uuid not null references public.feature_requests(id) on delete cascade,
  primary key (user_id, feature_id)
);

create index if not exists changelogs_channel_idx on public.changelogs (channel, published_at desc);
create index if not exists bug_reports_user_idx on public.bug_reports (user_id, created_at desc);
create index if not exists feature_requests_votes_idx on public.feature_requests (votes_count desc);

-- ---------- 2. FONCTIONS UTILITAIRES ----------
create or replace function public.is_admin()
returns boolean
language sql stable security definer set search_path = public
as $$
  select exists (select 1 from public.profiles where id = auth.uid() and role = 'admin');
$$;

create or replace function public.is_beta_or_admin()
returns boolean
language sql stable security definer set search_path = public
as $$
  select exists (select 1 from public.profiles where id = auth.uid() and role in ('beta', 'admin'));
$$;

-- ---------- 3. TRIGGER : profil créé à chaque inscription ----------
create or replace function public.handle_new_user()
returns trigger
language plpgsql security definer set search_path = public
as $$
begin
  insert into public.profiles (id, email, username)
  values (
    new.id,
    new.email,
    coalesce(nullif(trim(new.raw_user_meta_data ->> 'username'), ''), split_part(new.email, '@', 1))
  );
  return new;
end;
$$;

drop trigger if exists on_auth_user_created on auth.users;
create trigger on_auth_user_created
  after insert on auth.users
  for each row execute function public.handle_new_user();

-- ---------- 4. TRIGGER : un membre ne peut modifier que ses champs autorisés ----------
-- (username, windows_setup, beta_motivation, et beta_status uniquement 'none' -> 'pending')
create or replace function public.profiles_guard()
returns trigger
language plpgsql security definer set search_path = public
as $$
begin
  -- admin, ou requête sans utilisateur (éditeur SQL) : tout est permis
  if auth.uid() is null or public.is_admin() then
    return new;
  end if;

  new.id := old.id;
  new.email := old.email;
  new.badge_title := old.badge_title;
  new.created_at := old.created_at;
  new.beta_rejected_at := old.beta_rejected_at;

  -- révocation volontaire du titre de bêta-testeur
  if old.role = 'beta' and new.role = 'user' then
    new.beta_status := 'none';
    return new;
  end if;
  new.role := old.role;

  -- candidature : 'none' -> 'pending', ou 'rejected' -> 'pending' sept jours après le refus
  if old.beta_status = 'none' and new.beta_status = 'pending' then
    null;
  elsif old.beta_status = 'rejected' and new.beta_status = 'pending'
        and (old.beta_rejected_at is null or old.beta_rejected_at <= now() - interval '7 days') then
    null;
  else
    new.beta_status := old.beta_status;
  end if;

  return new;
end;
$$;

drop trigger if exists profiles_guard on public.profiles;
create trigger profiles_guard
  before update on public.profiles
  for each row execute function public.profiles_guard();

-- ---------- 5. TRIGGER : votes_count de la boîte à idées ----------
create or replace function public.sync_votes_count()
returns trigger
language plpgsql security definer set search_path = public
as $$
declare
  fid uuid;
begin
  fid := coalesce(new.feature_id, old.feature_id);
  update public.feature_requests
     set votes_count = (select count(*) from public.feature_votes where feature_id = fid)
   where id = fid;
  return null;
end;
$$;

drop trigger if exists feature_votes_count on public.feature_votes;
create trigger feature_votes_count
  after insert or delete on public.feature_votes
  for each row execute function public.sync_votes_count();

-- ---------- 6. ROW LEVEL SECURITY ----------
alter table public.profiles enable row level security;
alter table public.changelogs enable row level security;
alter table public.news enable row level security;
alter table public.bug_reports enable row level security;
alter table public.feature_requests enable row level security;
alter table public.feature_votes enable row level security;

-- profiles
drop policy if exists "profiles_select" on public.profiles;
create policy "profiles_select" on public.profiles for select
  using (id = auth.uid() or public.is_admin());

-- insertion de son propre profil (réparation automatique si le trigger n'a pas tourné)
drop policy if exists "profiles_insert_self" on public.profiles;
create policy "profiles_insert_self" on public.profiles for insert
  with check (id = auth.uid() and role = 'user' and beta_status = 'none');

drop policy if exists "profiles_update_self" on public.profiles;
create policy "profiles_update_self" on public.profiles for update
  using (id = auth.uid()) with check (id = auth.uid());

drop policy if exists "profiles_update_admin" on public.profiles;
create policy "profiles_update_admin" on public.profiles for update
  using (public.is_admin()) with check (public.is_admin());

-- changelogs
drop policy if exists "changelogs_select" on public.changelogs;
create policy "changelogs_select" on public.changelogs for select
  using (
    (is_published and channel = 'stable')
    or (is_published and channel = 'beta' and public.is_beta_or_admin())
    or public.is_admin()
  );

drop policy if exists "changelogs_admin_write" on public.changelogs;
create policy "changelogs_admin_write" on public.changelogs for all
  using (public.is_admin()) with check (public.is_admin());

-- news
drop policy if exists "news_select" on public.news;
create policy "news_select" on public.news for select
  using (is_published or public.is_admin());

drop policy if exists "news_admin_write" on public.news;
create policy "news_admin_write" on public.news for all
  using (public.is_admin()) with check (public.is_admin());

-- bug_reports
drop policy if exists "bugs_insert" on public.bug_reports;
create policy "bugs_insert" on public.bug_reports for insert
  with check (auth.uid() is not null and user_id = auth.uid());

drop policy if exists "bugs_select" on public.bug_reports;
create policy "bugs_select" on public.bug_reports for select
  using (user_id = auth.uid() or public.is_admin());

drop policy if exists "bugs_update_admin" on public.bug_reports;
create policy "bugs_update_admin" on public.bug_reports for update
  using (public.is_admin()) with check (public.is_admin());

drop policy if exists "bugs_delete_admin" on public.bug_reports;
create policy "bugs_delete_admin" on public.bug_reports for delete
  using (public.is_admin());

-- feature_requests
drop policy if exists "features_select" on public.feature_requests;
create policy "features_select" on public.feature_requests for select
  using (true);

drop policy if exists "features_insert" on public.feature_requests;
create policy "features_insert" on public.feature_requests for insert
  with check (auth.uid() is not null and user_id = auth.uid());

drop policy if exists "features_update_admin" on public.feature_requests;
create policy "features_update_admin" on public.feature_requests for update
  using (public.is_admin()) with check (public.is_admin());

drop policy if exists "features_delete_admin" on public.feature_requests;
create policy "features_delete_admin" on public.feature_requests for delete
  using (public.is_admin());

-- feature_votes (chacun ne voit que ses propres votes ; le compteur public est votes_count)
drop policy if exists "votes_select" on public.feature_votes;
create policy "votes_select" on public.feature_votes for select
  using (user_id = auth.uid() or public.is_admin());

drop policy if exists "votes_insert" on public.feature_votes;
create policy "votes_insert" on public.feature_votes for insert
  with check (auth.uid() is not null and user_id = auth.uid());

drop policy if exists "votes_delete" on public.feature_votes;
create policy "votes_delete" on public.feature_votes for delete
  using (user_id = auth.uid() or public.is_admin());

-- ---------- 6 bis. DROITS D'ACCÈS À L'API (indispensable sur les projets récents) ----------
-- Les nouveaux projets Supabase n'exposent plus automatiquement les tables créées en SQL.
-- La sécurité reste assurée par les règles RLS ci-dessus.
grant usage on schema public to anon, authenticated;
grant execute on function public.is_admin() to anon, authenticated;
grant execute on function public.is_beta_or_admin() to anon, authenticated;

grant select on public.changelogs, public.news, public.feature_requests to anon, authenticated;
grant select, insert, update on public.profiles to authenticated;
grant select, insert, update, delete on public.bug_reports to authenticated;
grant insert, update, delete on public.changelogs, public.news to authenticated;
grant insert, update, delete on public.feature_requests to authenticated;
grant select, insert, delete on public.feature_votes to authenticated;

-- ---------- 7. TON PREMIER COMPTE ADMIN ----------
-- Inscris-toi d'abord sur le site, puis exécute (en remplaçant l'adresse) :
--   update public.profiles set role = 'admin', badge_title = 'Fondateur' where email = 'ton@email.fr';



