-- =====================================================================
-- MIGRATION 12 (site 3.1) : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (bannières ciblées par rôle + bannière violette, restrictions bugs stable/bêta,
--  restriction « tous les téléchargements des versions stables »)
-- =====================================================================

-- ---------- 1. Annonces : public ciblé + niveau « spécial » (violet) ----------
alter table public.announcements add column if not exists audience text not null default 'all';
alter table public.announcements drop constraint if exists announcements_audience_check;
alter table public.announcements add constraint announcements_audience_check
  check (audience in ('all', 'admin', 'moderator', 'beta'));
alter table public.announcements drop constraint if exists announcements_level_check;
alter table public.announcements add constraint announcements_level_check
  check (level in ('low', 'medium', 'high', 'special'));

-- ---------- 2. Restrictions : rapports de bug séparés stable / bêta ----------
-- les nouvelles clés reprennent l'état de l'ancienne restriction « lock_bugs »
insert into public.site_settings (key, enabled)
  select 'lock_bugs_stable', coalesce((select enabled from public.site_settings where key = 'lock_bugs'), false)
  on conflict (key) do nothing;
insert into public.site_settings (key, enabled)
  select 'lock_bugs_beta', coalesce((select enabled from public.site_settings where key = 'lock_bugs'), false)
  on conflict (key) do nothing;
delete from public.site_settings where key = 'lock_bugs';

-- ---------- 3. Restriction : tous les téléchargements des versions stables ----------
insert into public.site_settings (key) values ('lock_stable_dl') on conflict (key) do nothing;

-- blocage des rapports de bug appliqué aussi côté base, selon le canal
drop policy if exists "bugs_insert" on public.bug_reports;
create policy "bugs_insert" on public.bug_reports for insert
  with check (
    (user_id is null or user_id = auth.uid())
    and (channel = 'stable' or public.is_beta_or_admin())
    and not public.is_locked(case when channel = 'beta' then 'lock_bugs_beta' else 'lock_bugs_stable' end)
  );


