-- =====================================================================
-- MIGRATION 13 (site 4.0 « Skript Apps ») : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (à lancer APRÈS la migration 12)
-- Rapports de bug, idées et changelogs deviennent propres à chaque application de la suite,
-- et les restrictions peuvent être posées application par application.
-- =====================================================================

-- ---------- 1. Colonne « app » (slug de l'application) ----------
-- les lignes existantes appartiennent toutes à Skript Draft (la seule application sortie)
alter table public.bug_reports      add column if not exists app text not null default 'skript-draft';
alter table public.changelogs       add column if not exists app text not null default 'skript-draft';
alter table public.feature_requests add column if not exists app text not null default 'skript-draft';

create index if not exists bug_reports_app_idx      on public.bug_reports (app);
create index if not exists changelogs_app_idx       on public.changelogs (app, channel, published_at desc);
create index if not exists feature_requests_app_idx on public.feature_requests (app);

-- ---------- 2. Restrictions par application ----------
-- Les restrictions d'une application sont stockées dans public.site_settings avec la clé « app:<slug>:<restriction> »
-- (ex. app:skript-draft:bugs_stable). Elles sont créées au premier enregistrement depuis le panel admin.
-- Les politiques ci-dessous appliquent aussi côté base les blocages des rapports de bug et des idées.

drop policy if exists "bugs_insert" on public.bug_reports;
create policy "bugs_insert" on public.bug_reports for insert
  with check (
    (user_id is null or user_id = auth.uid())
    and (channel = 'stable' or public.is_beta_or_admin())
    and not public.is_locked(case when channel = 'beta' then 'lock_bugs_beta' else 'lock_bugs_stable' end)
    and not public.is_locked('app:' || app || ':' || case when channel = 'beta' then 'bugs_beta' else 'bugs_stable' end)
  );

drop policy if exists "features_insert" on public.feature_requests;
create policy "features_insert" on public.feature_requests for insert
  with check (
    auth.uid() is not null and user_id = auth.uid() and not public.is_banned()
    and not public.is_locked('lock_ideas')
    and not public.is_locked('app:' || app || ':ideas')
  );

