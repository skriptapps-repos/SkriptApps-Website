-- Statistiques affichées dans l'espace Compte de QuickDrop
create or replace function public.qd_stats() returns jsonb
language plpgsql security definer set search_path = public as $$
declare me uuid := auth.uid();
begin
  if me is null then raise exception 'Compte Skript requis'; end if;
  return jsonb_build_object(
    'username', (select username from profiles where id = me),
    'admin', coalesce(public.is_admin(), false),
    'since', (select created_at from auth.users where id = me),
    'sent', (select count(*) from qd_transfers where sender = me and status = 'answered'),
    'received', (select count(*) from qd_transfers where recipient = me and status = 'answered'),
    'bytes', coalesce((select sum(size) from qd_transfers where sender = me and status = 'answered'), 0),
    'today', (select count(*) from qd_transfers where sender = me
      and (created_at at time zone 'Europe/Paris')::date = (now() at time zone 'Europe/Paris')::date));
end $$;
revoke all on function public.qd_stats() from public, anon;
grant execute on function public.qd_stats() to authenticated;

