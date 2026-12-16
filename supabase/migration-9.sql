-- =====================================================================
-- MIGRATION 9 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (affichage des pseudos et profils publics, sans dépendre de la vue profiles_public)
-- =====================================================================

-- pseudos à partir d'identifiants (auteurs des idées, actus, sujets d'aide…)
create or replace function public.usernames(ids uuid[])
returns table (id uuid, username text)
language sql stable security definer set search_path = public
as $$ select p.id, p.username from public.profiles p where p.id = any(ids); $$;

-- profil public d'un membre, par pseudo
create or replace function public.public_profile(name text)
returns table (id uuid, username text, role text, badge_title text, bio text, created_at timestamptz,
               windows_version text, pc_config jsonb, show_config boolean, friends_visibility text, is_banned boolean)
language sql stable security definer set search_path = public
as $$
  select p.id, p.username, p.role, p.badge_title, p.bio, p.created_at,
         case when p.show_config then p.windows_version end,
         case when p.show_config then p.pc_config end,
         p.show_config, p.friends_visibility,
         (p.ban_permanent or (p.banned_until is not null and p.banned_until > now()))
  from public.profiles p
  where lower(p.username) = lower(name)
  limit 1;
$$;

-- profil public d'un membre, par identifiant
create or replace function public.public_profile_by_id(uid uuid)
returns table (id uuid, username text, role text, badge_title text, bio text, created_at timestamptz,
               windows_version text, pc_config jsonb, show_config boolean, friends_visibility text, is_banned boolean)
language sql stable security definer set search_path = public
as $$
  select p.id, p.username, p.role, p.badge_title, p.bio, p.created_at,
         case when p.show_config then p.windows_version end,
         case when p.show_config then p.pc_config end,
         p.show_config, p.friends_visibility,
         (p.ban_permanent or (p.banned_until is not null and p.banned_until > now()))
  from public.profiles p
  where p.id = uid
  limit 1;
$$;

grant execute on function public.usernames(uuid[]), public.public_profile(text), public.public_profile_by_id(uuid) to anon, authenticated;



