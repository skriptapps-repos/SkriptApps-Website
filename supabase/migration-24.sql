-- Migration 24 (site 4.7) : droits manquants sur la configuration recommandée (oubli de la migration 15)
-- Les règles RLS existantes continuent de réserver l'écriture aux administrateurs.
grant select on public.app_configs to anon, authenticated;
grant insert, update, delete on public.app_configs to authenticated;
