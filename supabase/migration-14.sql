-- =====================================================================
-- MIGRATION 14 (site 4.1) : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (à lancer APRÈS la migration 13)
--  · Actualités : portée « général » / « site internet » / une application
--  · Forum d'aide : application concernée par chaque sujet
--  · Fonction publique beta_apps() : permet d'afficher le badge « Bêta » aux visiteurs
--    (les changelogs bêta eux-mêmes restent réservés aux bêta-testeurs)
-- =====================================================================

-- ---------- 1. Actualités : colonne « app » ----------
-- valeurs : 'general' (toute la suite), 'site' (le site internet) ou le slug d'une application
alter table public.news add column if not exists app text not null default 'general';
create index if not exists news_app_idx on public.news (app, published_at desc);

-- ---------- 2. Forum d'aide : colonne « app » ----------
-- les sujets existants concernaient Skript Draft (la seule application sortie à l'époque)
alter table public.help_posts add column if not exists app text not null default 'skript-draft';
create index if not exists help_posts_app_idx on public.help_posts (app);

-- ---------- 3. Applications ayant une version bêta publiée ----------
-- SECURITY DEFINER : ne renvoie que les slugs, jamais le contenu des changelogs bêta
create or replace function public.beta_apps()
returns table (app text)
language sql
stable
security definer
set search_path = public
as $$
  select distinct c.app from public.changelogs c where c.channel = 'beta' and c.is_published
$$;
revoke all on function public.beta_apps() from public;
grant execute on function public.beta_apps() to anon, authenticated;

