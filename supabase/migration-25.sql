-- Migration 25 (site 4.7) : configuration minimale en plus de la recommandée
-- Les valeurs déjà enregistrées (configuration recommandée) sont conservées.
alter table public.app_configs drop constraint if exists app_configs_field_check;
alter table public.app_configs add constraint app_configs_field_check check (field in (
  'cpu', 'ram', 'gpu', 'stockage', 'reseau', 'os',
  'min_cpu', 'min_ram', 'min_gpu', 'min_stockage', 'min_reseau', 'min_os'));

-- reprise de la migration 24 (sans effet si elle a déjà été exécutée)
grant select on public.app_configs to anon, authenticated;
grant insert, update, delete on public.app_configs to authenticated;
