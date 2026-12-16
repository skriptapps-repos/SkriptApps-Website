-- =====================================================================
-- MIGRATION 4 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (profil complet, rôle modérateur, badges, amis, forum d'aide, signalements, bans…)
-- Prérequis : migration-2.sql et migration-3.sql déjà exécutées.
-- =====================================================================

-- ---------- 1. PROFILS ----------
alter table public.profiles drop constraint if exists profiles_role_check;
alter table public.profiles add constraint profiles_role_check check (role in ('user', 'beta', 'moderator', 'admin'));

alter table public.profiles
  add column if not exists bio text,
  add column if not exists windows_version text,
  add column if not exists pc_config jsonb not null default '{}'::jsonb,
  add column if not exists show_config boolean not null default true,
  add column if not exists friends_visibility text not null default 'public',
  add column if not exists notify_major boolean not null default true,
  add column if not exists notify_beta boolean not null default true,
  add column if not exists banned_until timestamptz,
  add column if not exists ban_permanent boolean not null default false,
  add column if not exists ban_reason text;

alter table public.profiles drop constraint if exists profiles_friends_visibility_check;
alter table public.profiles add constraint profiles_friends_visibility_check check (friends_visibility in ('public', 'friends', 'private'));

update public.profiles set windows_version = windows_setup where windows_version is null and windows_setup is not null;

-- pseudos uniques (insensible à la casse) : on renomme d'abord les doublons existants
with d as (
  select id, row_number() over (partition by lower(username) order by created_at, id) as rn
  from public.profiles where username is not null
)
update public.profiles p
   set username = left(p.username, 18) || '_' || substr(p.id::text, 1, 4)
  from d where d.id = p.id and d.rn > 1;

create unique index if not exists profiles_username_lower_idx on public.profiles (lower(username));

-- ---------- 2. AUTRES TABLES EXISTANTES ----------
alter table public.changelogs add column if not exists portable_url text;
alter table public.news add column if not exists author_id uuid references public.profiles(id) on delete set null;

alter table public.bug_reports alter column user_id drop not null;
alter table public.bug_reports add column if not exists pc_config jsonb not null default '{}'::jsonb;
alter table public.bug_reports add column if not exists contact text;

alter table public.feature_requests add column if not exists votes_up int not null default 0;
alter table public.feature_requests add column if not exists votes_down int not null default 0;
alter table public.feature_votes add column if not exists value smallint not null default 1;
alter table public.feature_votes drop constraint if exists feature_votes_value_check;
alter table public.feature_votes add constraint feature_votes_value_check check (value in (1, -1));

-- ---------- 3. NOUVELLES TABLES ----------
create table if not exists public.user_badges (
  user_id uuid not null references public.profiles(id) on delete cascade,
  badge_id text not null,
  status text not null check (status in ('granted', 'blocked')),
  created_at timestamptz not null default now(),
  primary key (user_id, badge_id)
);

create table if not exists public.news_hearts (
  user_id uuid not null references public.profiles(id) on delete cascade,
  news_id uuid not null references public.news(id) on delete cascade,
  primary key (user_id, news_id)
);

create table if not exists public.friendships (
  id uuid primary key default gen_random_uuid(),
  requester uuid not null references public.profiles(id) on delete cascade,
  addressee uuid not null references public.profiles(id) on delete cascade,
  status text not null default 'pending' check (status in ('pending', 'accepted')),
  created_at timestamptz not null default now(),
  check (requester <> addressee)
);
create unique index if not exists friendships_pair_idx on public.friendships (least(requester, addressee), greatest(requester, addressee));

create table if not exists public.help_posts (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles(id) on delete cascade,
  title text not null,
  description text not null,
  status text not null default 'open' check (status in ('open', 'resolved')),
  created_at timestamptz not null default now()
);

create table if not exists public.help_comments (
  id uuid primary key default gen_random_uuid(),
  post_id uuid not null references public.help_posts(id) on delete cascade,
  user_id uuid not null references public.profiles(id) on delete cascade,
  body text not null,
  is_solution boolean not null default false,
  created_at timestamptz not null default now()
);
create index if not exists help_comments_post_idx on public.help_comments (post_id, created_at);

create table if not exists public.help_hearts (
  user_id uuid not null references public.profiles(id) on delete cascade,
  kind text not null check (kind in ('post', 'comment')),
  target_id uuid not null,
  primary key (user_id, kind, target_id)
);

create table if not exists public.reports (
  id uuid primary key default gen_random_uuid(),
  reporter_id uuid references public.profiles(id) on delete set null,
  target_type text not null check (target_type in ('profile', 'username', 'bio', 'idea', 'help_post', 'help_comment')),
  target_id uuid not null,
  target_user_id uuid references public.profiles(id) on delete set null,
  reason text not null check (reason in ('spam', 'harassment', 'inappropriate', 'impersonation', 'dangerous', 'other')),
  details text,
  snapshot text,
  status text not null default 'open' check (status in ('open', 'dismissed', 'actioned')),
  handled_by uuid references public.profiles(id) on delete set null,
  created_at timestamptz not null default now()
);
create index if not exists reports_status_idx on public.reports (status, created_at desc);

-- ---------- 4. FONCTIONS ----------
create or replace function public.is_staff()
returns boolean language sql stable security definer set search_path = public
as $$ select exists (select 1 from public.profiles where id = auth.uid() and role in ('admin', 'moderator')); $$;

create or replace function public.is_banned()
returns boolean language sql stable security definer set search_path = public
as $$ select exists (select 1 from public.profiles where id = auth.uid() and (ban_permanent or banned_until > now())); $$;

create or replace function public.is_founder(uid uuid)
returns boolean language sql stable security definer set search_path = public
as $$ select exists (select 1 from public.user_badges where user_id = uid and badge_id = 'founder' and status = 'granted'); $$;

create or replace function public.is_protected(uid uuid)
returns boolean language sql stable security definer set search_path = public
as $$
  select exists (select 1 from public.profiles where id = uid and (role = 'admin' or badge_title in ('founder', 'cofounder', 'administrator')))
      or exists (select 1 from public.user_badges where user_id = uid and badge_id in ('founder', 'cofounder') and status = 'granted');
$$;

create or replace function public.username_taken(name text)
returns boolean language sql stable security definer set search_path = public
as $$ select exists (select 1 from public.profiles where lower(username) = lower(name)); $$;

-- tous les badges débloqués (fonction interne, non exposée)
create or replace function public.all_badges()
returns table (user_id uuid, badge_id text)
language sql stable security definer set search_path = public
as $$
with s as (
  select p.id, p.role, p.created_at,
    row_number() over (order by p.created_at, p.id) as rn,
    (select count(*) from public.bug_reports b where b.user_id = p.id and b.status = 'resolved') as bugs,
    (select count(*) from public.feature_requests f where f.user_id = p.id and f.status in ('planned', 'in_progress', 'completed')) as ideas,
    (select count(*) from public.help_comments c where c.user_id = p.id and c.is_solution) as sols,
    (select count(*) from public.friendships fr where fr.status = 'accepted' and p.id in (fr.requester, fr.addressee)) as friends,
    (select count(*) from public.news_hearts h where h.user_id = p.id) as hearts
  from public.profiles p
),
auto as (
  select id as uid, 'administrator'::text as bid from s where role = 'admin'
  union all select id, 'moderator' from s where role = 'moderator'
  union all select id, 'beta_emeritus' from s where role = 'beta'
  union all select id, 'bug_hunter' from s where bugs >= 10
  union all select id, 'bug_exterminator' from s where bugs >= 5
  union all select id, 'eagle_eye' from s where bugs >= 1
  union all select id, 'ideator' from s where ideas >= 10
  union all select id, 'visionary' from s where ideas >= 5
  union all select id, 'contributor' from s where ideas >= 1
  union all select id, 'mentor' from s where sols >= 10
  union all select id, 'ambassador' from s where friends >= 5
  union all select id, 'supporter' from s where hearts >= 10
  union all select id, 'pioneer' from s where rn <= 20
  union all select id, 'regular' from s where created_at <= now() - interval '30 days'
  union all select id, 'loyal' from s where created_at <= now() - interval '6 months'
  union all select id, 'veteran' from s where created_at <= now() - interval '1 year'
  union all select id, 'elder' from s where created_at <= now() - interval '2 years'
  union all select id, 'dean' from s where created_at <= now() - interval '3 years'
  union all select ub.user_id, ub.badge_id from public.user_badges ub where ub.status = 'granted'
),
base as (
  select distinct a.uid, a.bid from auto a
  where not exists (select 1 from public.user_badges ub where ub.user_id = a.uid and ub.badge_id = a.bid and ub.status = 'blocked')
),
perf as (
  select uid, 'perfectionist'::text as bid from base
  where bid in ('beta_emeritus', 'bug_hunter', 'bug_exterminator', 'eagle_eye', 'ideator', 'visionary', 'contributor', 'translator', 'designer', 'windows_tester', 'mentor', 'ambassador', 'supporter', 'pioneer', 'veteran', 'regular', 'loyal', 'elder', 'dean')
  group by uid having count(distinct bid) = 19
),
adm as (
  select s.id as uid, c.bid
  from s cross join (values ('founder'), ('cofounder'), ('administrator'), ('moderator'), ('beta_emeritus'), ('bug_hunter'), ('bug_exterminator'), ('eagle_eye'), ('ideator'), ('visionary'), ('contributor'), ('translator'), ('designer'), ('windows_tester'), ('mentor'), ('ambassador'), ('supporter'), ('pioneer'), ('perfectionist'), ('veteran'), ('regular'), ('loyal'), ('elder'), ('dean')) as c(bid)
  where s.role = 'admin'
    and not exists (select 1 from public.user_badges ub where ub.user_id = s.id and ub.badge_id = c.bid and ub.status = 'blocked')
)
select uid, bid from base
union select uid, bid from perf
union select uid, bid from adm;
$$;

create or replace function public.user_badges_of(uid uuid)
returns table (badge_id text)
language sql stable security definer set search_path = public
as $$ select a.badge_id from public.all_badges() a where a.user_id = uid; $$;

create or replace function public.badge_rarity()
returns table (badge_id text, holders bigint, total bigint)
language sql stable security definer set search_path = public
as $$
  select a.badge_id, count(*)::bigint, (select count(*) from public.profiles)::bigint
  from public.all_badges() a group by a.badge_id;
$$;

create or replace function public.visible_friends(target uuid)
returns table (friend_id uuid, friend_username text)
language plpgsql stable security definer set search_path = public
as $$
declare
  vis text;
  me uuid := auth.uid();
begin
  select friends_visibility into vis from public.profiles where profiles.id = target;
  if vis is null then return; end if;
  if vis = 'private' and not (me = target or public.is_admin()) then return; end if;
  if vis = 'friends' and not (
       me = target or public.is_admin()
       or exists (select 1 from public.friendships f where f.status = 'accepted'
                  and ((f.requester = me and f.addressee = target) or (f.addressee = me and f.requester = target)))
     ) then return; end if;
  return query
    select p.id, p.username
    from public.profiles p
    join public.friendships f on f.status = 'accepted'
      and ((f.requester = target and f.addressee = p.id) or (f.addressee = target and f.requester = p.id))
    order by p.username;
end;
$$;

create or replace function public.admin_delete_user(target uuid)
returns void
language plpgsql security definer set search_path = public, auth
as $$
begin
  if not public.is_admin() then raise exception 'Réservé aux administrateurs'; end if;
  if target = auth.uid() then raise exception 'Tu ne peux pas supprimer ton propre compte ici'; end if;
  if public.is_protected(target) and not public.is_founder(auth.uid()) then
    raise exception 'Ce compte est protégé : seul un fondateur peut le supprimer';
  end if;
  delete from auth.users where id = target;
end;
$$;

revoke execute on function public.all_badges() from public, anon, authenticated;
grant execute on function public.is_staff(), public.is_banned(), public.is_founder(uuid), public.is_protected(uuid),
  public.username_taken(text), public.user_badges_of(uuid), public.badge_rarity(), public.visible_friends(uuid)
  to anon, authenticated;
grant execute on function public.admin_delete_user(uuid) to authenticated;

-- ---------- 5. VUE PUBLIQUE DES PROFILS (sans e-mail) ----------
create or replace view public.profiles_public as
select id, username, role, badge_title, bio, created_at,
  case when show_config then windows_version end as windows_version,
  case when show_config then pc_config end as pc_config,
  show_config, friends_visibility,
  (ban_permanent or (banned_until is not null and banned_until > now())) as is_banned
from public.profiles;
grant select on public.profiles_public to anon, authenticated;

-- ---------- 6. TRIGGERS ----------
-- création du profil : pseudo unique
create or replace function public.handle_new_user()
returns trigger
language plpgsql security definer set search_path = public
as $$
declare
  base text := coalesce(nullif(trim(new.raw_user_meta_data ->> 'username'), ''), split_part(new.email, '@', 1));
  candidate text := base;
begin
  while exists (select 1 from public.profiles where lower(username) = lower(candidate)) loop
    candidate := left(base, 18) || '_' || substr(md5(random()::text), 1, 4);
  end loop;
  insert into public.profiles (id, email, username) values (new.id, new.email, candidate);
  return new;
end;
$$;

-- garde-fou sur les modifications de profil
create or replace function public.profiles_guard()
returns trigger
language plpgsql security definer set search_path = public
as $$
begin
  if auth.uid() is null then return new; end if;

  if public.is_admin() then
    if new.role is distinct from old.role then
      if old.id = auth.uid() then
        new.role := old.role;
      elsif public.is_protected(old.id) and not public.is_founder(auth.uid()) then
        raise exception 'Ce rôle est protégé : seul un fondateur peut le modifier.';
      end if;
    end if;
    if (new.banned_until is distinct from old.banned_until or new.ban_permanent is distinct from old.ban_permanent)
       and old.id <> auth.uid() and public.is_protected(old.id) and not public.is_founder(auth.uid()) then
      raise exception 'Ce compte est protégé.';
    end if;
    return new;
  end if;

  new.id := old.id;
  new.email := old.email;
  new.created_at := old.created_at;
  new.beta_rejected_at := old.beta_rejected_at;
  new.banned_until := old.banned_until;
  new.ban_permanent := old.ban_permanent;
  new.ban_reason := old.ban_reason;

  if old.role = 'beta' and new.role = 'user' then
    new.beta_status := 'none';
  else
    new.role := old.role;
    if old.beta_status = 'none' and new.beta_status = 'pending' then
      null;
    elsif old.beta_status = 'rejected' and new.beta_status = 'pending'
          and (old.beta_rejected_at is null or old.beta_rejected_at <= now() - interval '7 days') then
      null;
    else
      new.beta_status := old.beta_status;
    end if;
  end if;

  -- badge affiché : uniquement un badge débloqué (ou aucun)
  if new.badge_title is distinct from old.badge_title and new.badge_title is not null
     and not exists (select 1 from public.user_badges_of(old.id) b where b.badge_id = new.badge_title) then
    new.badge_title := old.badge_title;
  end if;

  return new;
end;
$$;

-- votes positifs / négatifs des idées
create or replace function public.sync_votes_count()
returns trigger
language plpgsql security definer set search_path = public
as $$
declare
  fid uuid := coalesce(new.feature_id, old.feature_id);
begin
  update public.feature_requests set
    votes_up = (select count(*) from public.feature_votes where feature_id = fid and value = 1),
    votes_down = (select count(*) from public.feature_votes where feature_id = fid and value = -1),
    votes_count = (select coalesce(sum(value), 0) from public.feature_votes where feature_id = fid)
  where id = fid;
  return null;
end;
$$;

drop trigger if exists feature_votes_count on public.feature_votes;
create trigger feature_votes_count
  after insert or update or delete on public.feature_votes
  for each row execute function public.sync_votes_count();

update public.feature_votes set value = 1 where value is null;

-- ---------- 7. CONVERSION DES ANCIENS BADGES (libellé -> identifiant) ----------
update public.profiles set badge_title = case badge_title
  when 'Fondateur' then 'founder' when 'Membre Fondateur' then 'cofounder' when 'Administrateur' then 'administrator'
  when 'Modérateur' then 'moderator' when 'Bêta-Testeur Émérite' then 'beta_emeritus' when 'Chasseur de Bugs' then 'bug_hunter'
  when 'Exterminateur de Bugs' then 'bug_exterminator' when 'Œil de Lynx' then 'eagle_eye' when 'Idéateur' then 'ideator'
  when 'Visionnaire' then 'visionary' when 'Contributeur' then 'contributor' when 'Traducteur' then 'translator'
  when 'Designer' then 'designer' when 'Testeur Windows' then 'windows_tester' when 'Mentor' then 'mentor'
  when 'Ambassadeur' then 'ambassador' when 'Supporter' then 'supporter' when 'Pionnier' then 'pioneer'
  when 'Perfectionniste' then 'perfectionist' when 'Vétéran' then 'veteran' else badge_title end
where badge_title is not null;

insert into public.user_badges (user_id, badge_id, status)
select id, badge_title, 'granted' from public.profiles where badge_title in ('founder', 'cofounder')
on conflict do nothing;

-- ---------- 8. SÉCURITÉ (RLS) ----------
alter table public.user_badges enable row level security;
alter table public.news_hearts enable row level security;
alter table public.friendships enable row level security;
alter table public.help_posts enable row level security;
alter table public.help_comments enable row level security;
alter table public.help_hearts enable row level security;
alter table public.reports enable row level security;

-- bugs : envoi anonyme possible, gestion par le staff (admin + modérateur)
drop policy if exists "bugs_insert" on public.bug_reports;
create policy "bugs_insert" on public.bug_reports for insert
  with check ((user_id is null or user_id = auth.uid()) and (channel = 'stable' or public.is_beta_or_admin()));
drop policy if exists "bugs_select" on public.bug_reports;
create policy "bugs_select" on public.bug_reports for select using (user_id = auth.uid() or public.is_staff());
drop policy if exists "bugs_update_admin" on public.bug_reports;
drop policy if exists "bugs_update_staff" on public.bug_reports;
create policy "bugs_update_staff" on public.bug_reports for update using (public.is_staff()) with check (public.is_staff());
drop policy if exists "bugs_delete_admin" on public.bug_reports;
drop policy if exists "bugs_delete_staff" on public.bug_reports;
create policy "bugs_delete_staff" on public.bug_reports for delete using (public.is_staff());

-- idées : gestion par le staff, votes publics
drop policy if exists "features_update_admin" on public.feature_requests;
drop policy if exists "features_update_staff" on public.feature_requests;
create policy "features_update_staff" on public.feature_requests for update using (public.is_staff()) with check (public.is_staff());
drop policy if exists "features_delete_admin" on public.feature_requests;
drop policy if exists "features_delete_staff" on public.feature_requests;
create policy "features_delete_staff" on public.feature_requests for delete using (public.is_staff());

drop policy if exists "votes_select" on public.feature_votes;
create policy "votes_select" on public.feature_votes for select using (true);
drop policy if exists "votes_update" on public.feature_votes;
create policy "votes_update" on public.feature_votes for update using (user_id = auth.uid()) with check (user_id = auth.uid());

-- badges
drop policy if exists "user_badges_select" on public.user_badges;
create policy "user_badges_select" on public.user_badges for select using (user_id = auth.uid() or public.is_admin());
drop policy if exists "user_badges_admin" on public.user_badges;
create policy "user_badges_admin" on public.user_badges for all using (public.is_admin()) with check (public.is_admin());

-- cœurs sur les actus
drop policy if exists "news_hearts_select" on public.news_hearts;
create policy "news_hearts_select" on public.news_hearts for select using (true);
drop policy if exists "news_hearts_insert" on public.news_hearts;
create policy "news_hearts_insert" on public.news_hearts for insert with check (user_id = auth.uid() and not public.is_banned());
drop policy if exists "news_hearts_delete" on public.news_hearts;
create policy "news_hearts_delete" on public.news_hearts for delete using (user_id = auth.uid());

-- amis
drop policy if exists "friends_select" on public.friendships;
create policy "friends_select" on public.friendships for select using (requester = auth.uid() or addressee = auth.uid() or public.is_admin());
drop policy if exists "friends_insert" on public.friendships;
create policy "friends_insert" on public.friendships for insert with check (requester = auth.uid() and status = 'pending' and not public.is_banned());
drop policy if exists "friends_update" on public.friendships;
create policy "friends_update" on public.friendships for update using (addressee = auth.uid()) with check (addressee = auth.uid());
drop policy if exists "friends_delete" on public.friendships;
create policy "friends_delete" on public.friendships for delete using (requester = auth.uid() or addressee = auth.uid() or public.is_admin());

-- forum d'aide
drop policy if exists "help_posts_select" on public.help_posts;
create policy "help_posts_select" on public.help_posts for select using (true);
drop policy if exists "help_posts_insert" on public.help_posts;
create policy "help_posts_insert" on public.help_posts for insert with check (user_id = auth.uid() and not public.is_banned());
drop policy if exists "help_posts_update" on public.help_posts;
create policy "help_posts_update" on public.help_posts for update using (user_id = auth.uid() or public.is_staff()) with check (user_id = auth.uid() or public.is_staff());
drop policy if exists "help_posts_delete" on public.help_posts;
create policy "help_posts_delete" on public.help_posts for delete using (user_id = auth.uid() or public.is_staff());

drop policy if exists "help_comments_select" on public.help_comments;
create policy "help_comments_select" on public.help_comments for select using (true);
drop policy if exists "help_comments_insert" on public.help_comments;
create policy "help_comments_insert" on public.help_comments for insert
  with check (user_id = auth.uid() and not public.is_banned()
              and exists (select 1 from public.help_posts p where p.id = post_id and p.status = 'open'));
drop policy if exists "help_comments_update" on public.help_comments;
create policy "help_comments_update" on public.help_comments for update
  using (exists (select 1 from public.help_posts p where p.id = post_id and p.user_id = auth.uid()) or public.is_staff());
drop policy if exists "help_comments_delete" on public.help_comments;
create policy "help_comments_delete" on public.help_comments for delete using (user_id = auth.uid() or public.is_staff());

drop policy if exists "help_hearts_select" on public.help_hearts;
create policy "help_hearts_select" on public.help_hearts for select using (true);
drop policy if exists "help_hearts_insert" on public.help_hearts;
create policy "help_hearts_insert" on public.help_hearts for insert with check (user_id = auth.uid() and not public.is_banned());
drop policy if exists "help_hearts_delete" on public.help_hearts;
create policy "help_hearts_delete" on public.help_hearts for delete using (user_id = auth.uid());

-- signalements
drop policy if exists "reports_insert" on public.reports;
create policy "reports_insert" on public.reports for insert with check (reporter_id = auth.uid() and not public.is_banned());
drop policy if exists "reports_select" on public.reports;
create policy "reports_select" on public.reports for select using (public.is_staff() or reporter_id = auth.uid());
drop policy if exists "reports_update" on public.reports;
create policy "reports_update" on public.reports for update using (public.is_staff()) with check (public.is_staff());
drop policy if exists "reports_delete" on public.reports;
create policy "reports_delete" on public.reports for delete using (public.is_staff());

-- ---------- 9. DROITS D'ACCÈS À L'API ----------
grant select on public.news_hearts, public.help_posts, public.help_comments, public.help_hearts, public.feature_votes to anon, authenticated;
grant insert on public.bug_reports to anon;
grant select, insert, update, delete on public.bug_reports to authenticated;
grant select, insert, update, delete on public.user_badges to authenticated;
grant insert, delete on public.news_hearts to authenticated;
grant select, insert, delete on public.friendships to authenticated;
grant update (status) on public.friendships to authenticated;
grant insert, update, delete on public.help_posts to authenticated;
grant insert, delete on public.help_comments to authenticated;
grant update (is_solution) on public.help_comments to authenticated;
grant insert, delete on public.help_hearts to authenticated;
grant select, insert, update, delete on public.reports to authenticated;
grant update on public.feature_votes to authenticated;
grant delete on public.feature_requests to authenticated;



