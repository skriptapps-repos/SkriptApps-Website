-- =====================================================================
--  Migration 23 (site 4.6) : droits sync / amis + portée des annonces
--  À exécuter dans Supabase AVANT de déployer le site 4.6.
-- =====================================================================

-- ---------- 1. Droits manquants des migrations 21 et 22 ----------
-- sans eux, PostgREST refuse /api/app/sync, /api/app/friends et /api/app/transfers
grant select, insert, delete on public.device_transfers to authenticated;
grant select, insert, delete on public.course_transfers to authenticated;
grant execute on function public.user_banned(uuid), public.can_share(uuid), public.my_friends() to authenticated;

-- ---------- 2. Liste d'amis : jamais de pseudo NULL ----------
create or replace function public.my_friends() returns table (id uuid, username text) language sql stable security definer set search_path = public
as $$ select p.id, coalesce(nullif(trim(p.username), ''), 'Membre')::text from public.friendships f
  join public.profiles p on p.id = case when f.requester = auth.uid() then f.addressee else f.requester end
  where f.status = 'accepted' and auth.uid() in (f.requester, f.addressee) order by 2; $$;

-- ---------- 3. Annonces : où afficher ----------
-- 'all' (site et applications), 'site' (site internet seul) ou le slug d'une application
alter table public.announcements add column if not exists scope text not null default 'all';
create index if not exists announcements_scope_idx on public.announcements (scope, ends_at);
