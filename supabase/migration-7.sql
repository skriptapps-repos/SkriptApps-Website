-- =====================================================================
-- MIGRATION 7 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (idées épinglées, bannissements encadrés + contestations, protection des comptes admin)
-- =====================================================================

-- ---------- 1. Idées épinglées ----------
alter table public.feature_requests add column if not exists pinned_at timestamptz;
create index if not exists feature_requests_pinned_idx on public.feature_requests (pinned_at desc nulls last);

-- ---------- 2. Tables des bannissements ----------
create table if not exists public.bans (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles(id) on delete cascade,
  banned_by uuid references public.profiles(id) on delete set null,
  reason text not null,
  description text,
  screenshots text[] not null default '{}',
  permanent boolean not null default false,
  banned_until timestamptz,
  created_at timestamptz not null default now(),
  lifted_at timestamptz,
  lifted_by uuid references public.profiles(id) on delete set null
);
create index if not exists bans_user_idx on public.bans (user_id, created_at desc);

create table if not exists public.ban_appeals (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references public.profiles(id) on delete cascade,
  ban_id uuid references public.bans(id) on delete set null,
  message text not null,
  status text not null default 'open' check (status in ('open', 'accepted', 'rejected')),
  created_at timestamptz not null default now(),
  handled_by uuid references public.profiles(id) on delete set null,
  handled_at timestamptz
);
create unique index if not exists ban_appeals_open_idx on public.ban_appeals (user_id) where status = 'open';

alter table public.bans enable row level security;
alter table public.ban_appeals enable row level security;

drop policy if exists "bans_select" on public.bans;
create policy "bans_select" on public.bans for select using (public.is_admin());

drop policy if exists "appeals_select" on public.ban_appeals;
create policy "appeals_select" on public.ban_appeals for select using (user_id = auth.uid() or public.is_admin());
drop policy if exists "appeals_update" on public.ban_appeals;
create policy "appeals_update" on public.ban_appeals for update using (public.is_admin()) with check (public.is_admin());

grant select on public.bans to authenticated;
grant select, update on public.ban_appeals to authenticated;

-- ---------- 3. Fonctions ----------
create or replace function public.is_admin_user(uid uuid)
returns boolean language sql stable security definer set search_path = public
as $$ select exists (select 1 from public.profiles where id = uid and role = 'admin'); $$;
grant execute on function public.is_admin_user(uuid) to anon, authenticated;

-- bannir (admin ou modérateur) : toutes les règles sont vérifiées ici
create or replace function public.apply_ban(target uuid, perm boolean, until_ts timestamptz, reason_label text, descr text, shots text[])
returns void
language plpgsql security definer set search_path = public
as $$
declare
  actor uuid := auth.uid();
  actor_role text;
  target_role text;
begin
  select role into actor_role from public.profiles where id = actor;
  if actor is null or actor_role is null or actor_role not in ('admin', 'moderator') then
    raise exception 'Action réservée à l''équipe de modération.';
  end if;
  select role into target_role from public.profiles where id = target;
  if target_role is null then raise exception 'Compte introuvable.'; end if;
  if target = actor then raise exception 'Tu ne peux pas te bannir toi-même.'; end if;
  if target_role = 'admin' then raise exception 'Un administrateur ne peut pas être banni.'; end if;
  if public.is_protected(target) and not public.is_founder(actor) then
    raise exception 'Ce compte est protégé : seul un fondateur peut le sanctionner.';
  end if;
  if actor_role = 'moderator' then
    if target_role = 'moderator' then raise exception 'Un modérateur ne peut pas bannir un autre modérateur.'; end if;
    if perm or until_ts is null or until_ts > now() + interval '30 days 1 minute' then
      raise exception 'Un modérateur ne peut pas bannir pour plus de 30 jours.';
    end if;
  end if;
  if not perm and (until_ts is null or until_ts <= now()) then raise exception 'Durée de bannissement invalide.'; end if;

  perform set_config('app.bypass_guard', '1', true);
  update public.profiles
     set ban_permanent = perm, banned_until = case when perm then null else until_ts end, ban_reason = left(reason_label, 300)
   where id = target;
  update public.bans set lifted_at = now(), lifted_by = actor where user_id = target and lifted_at is null;
  insert into public.bans (user_id, banned_by, reason, description, screenshots, permanent, banned_until)
  values (target, actor, left(reason_label, 300), left(coalesce(descr, ''), 2000), coalesce(shots, '{}'), perm, case when perm then null else until_ts end);
end;
$$;

-- lever un bannissement (admin)
create or replace function public.lift_ban(target uuid)
returns void
language plpgsql security definer set search_path = public
as $$
begin
  if not public.is_admin() then raise exception 'Réservé aux administrateurs.'; end if;
  perform set_config('app.bypass_guard', '1', true);
  update public.profiles set ban_permanent = false, banned_until = null, ban_reason = null where id = target;
  update public.bans set lifted_at = now(), lifted_by = auth.uid() where user_id = target and lifted_at is null;
end;
$$;

-- contester son bannissement (le compte banni écrit aux administrateurs)
create or replace function public.submit_appeal(msg text)
returns uuid
language plpgsql security definer set search_path = public
as $$
declare
  me uuid := auth.uid();
  active_ban uuid;
  new_id uuid;
begin
  if me is null then raise exception 'Connexion requise.'; end if;
  if not public.is_banned() then raise exception 'Ton compte n''est pas banni.'; end if;
  if length(trim(coalesce(msg, ''))) < 30 then raise exception 'Explique ta demande en au moins 30 caractères.'; end if;
  if exists (select 1 from public.ban_appeals where user_id = me and status = 'open') then
    raise exception 'Une contestation est déjà en cours d''examen.';
  end if;
  select id into active_ban from public.bans where user_id = me and lifted_at is null order by created_at desc limit 1;
  insert into public.ban_appeals (user_id, ban_id, message) values (me, active_ban, left(trim(msg), 3000)) returning id into new_id;
  return new_id;
end;
$$;

grant execute on function public.apply_ban(uuid, boolean, timestamptz, text, text, text[]) to authenticated;
grant execute on function public.lift_ban(uuid) to authenticated;
grant execute on function public.submit_appeal(text) to authenticated;

-- suppression d'un compte : jamais un administrateur (ni soi-même)
create or replace function public.admin_delete_user(target uuid)
returns void
language plpgsql security definer set search_path = public, auth
as $$
begin
  if not public.is_admin() then raise exception 'Réservé aux administrateurs.'; end if;
  if target = auth.uid() then raise exception 'Tu ne peux pas supprimer ton propre compte.'; end if;
  if public.is_admin_user(target) then raise exception 'Le compte d''un administrateur ne peut pas être supprimé.'; end if;
  if public.is_protected(target) and not public.is_founder(auth.uid()) then
    raise exception 'Ce compte est protégé : seul un fondateur peut le supprimer.';
  end if;
  delete from auth.users where id = target;
end;
$$;

-- ---------- 4. Garde-fou des profils ----------
create or replace function public.profiles_guard()
returns trigger
language plpgsql security definer set search_path = public
as $$
begin
  -- appelé depuis apply_ban / lift_ban
  if current_setting('app.bypass_guard', true) = '1' then return new; end if;
  -- éditeur SQL : tout est permis
  if auth.uid() is null then return new; end if;

  if public.is_admin() then
    if old.id <> auth.uid() and old.role = 'admin' then
      raise exception 'Le compte d''un autre administrateur ne peut pas être modifié.';
    end if;
    if new.role is distinct from old.role then
      if old.id = auth.uid() then
        new.role := old.role;
      elsif public.is_protected(old.id) and not public.is_founder(auth.uid()) then
        raise exception 'Ce rôle est protégé : seul un fondateur peut le modifier.';
      end if;
    end if;
    if new.banned_until is distinct from old.banned_until
       or new.ban_permanent is distinct from old.ban_permanent
       or new.ban_reason is distinct from old.ban_reason then
      raise exception 'Utilise le formulaire de bannissement.';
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

  if new.badge_title is distinct from old.badge_title and new.badge_title is not null
     and not exists (select 1 from public.user_badges_of(old.id) b where b.badge_id = new.badge_title) then
    new.badge_title := old.badge_title;
  end if;

  return new;
end;
$$;

-- badges : un admin ne peut pas modifier ceux d'un autre administrateur
drop policy if exists "user_badges_admin" on public.user_badges;
create policy "user_badges_admin" on public.user_badges for all
  using (public.is_admin() and (user_id = auth.uid() or not public.is_admin_user(user_id)))
  with check (public.is_admin() and (user_id = auth.uid() or not public.is_admin_user(user_id)));

-- ---------- 5. Preuves de bannissement (captures) ----------
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('ban-evidence', 'ban-evidence', true, 5242880, array['image/png', 'image/jpeg', 'image/webp', 'image/gif'])
on conflict (id) do update
  set public = true, file_size_limit = 5242880, allowed_mime_types = array['image/png', 'image/jpeg', 'image/webp', 'image/gif'];

drop policy if exists "ban_evidence_insert" on storage.objects;
create policy "ban_evidence_insert" on storage.objects for insert to anon, authenticated
  with check (bucket_id = 'ban-evidence');



