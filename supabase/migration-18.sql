-- QuickDrop par Internet : réservé aux comptes, 500 Mo par fichier, 3 envois par jour (heure de Paris)
create table if not exists public.qd_transfers (
  id uuid primary key default gen_random_uuid(),
  sender uuid not null references auth.users(id) on delete cascade,
  recipient uuid not null references auth.users(id) on delete cascade,
  device text not null, name text not null, size bigint not null,
  status text not null default 'wait', offer text, answer text,
  created_at timestamptz not null default now()
);
alter table public.qd_transfers enable row level security; -- accès uniquement par la fonction

create or replace function public.qd_online(p jsonb) returns jsonb
language plpgsql security definer set search_path = public as $$
declare me uuid := auth.uid(); dest uuid; used int; t qd_transfers; act text := p->>'action';
begin
  if me is null or exists (select 1 from profiles where id = me and (ban_permanent or banned_until > now())) then
    raise exception 'Compte Skript requis';
  end if;
  select count(*) into used from qd_transfers where sender = me
    and (created_at at time zone 'Europe/Paris')::date = (now() at time zone 'Europe/Paris')::date;
  if act = 'create' then
    perform pg_advisory_xact_lock(hashtext(me::text)); -- deux envois simultanés ne contournent pas la limite
    select count(*) into used from qd_transfers where sender = me
      and (created_at at time zone 'Europe/Paris')::date = (now() at time zone 'Europe/Paris')::date;
    if used >= 3 then raise exception 'Limite de 3 fichiers par jour atteinte'; end if;
    if coalesce((p->>'size')::bigint, -1) not between 0 and 524288000 then raise exception 'Fichier limité à 500 Mo'; end if;
    if coalesce(p->>'to', '') = '' then dest := me; -- un autre de mes appareils
    else
      select pr.id into dest from profiles pr join friendships f on f.status = 'accepted'
        and ((f.requester = me and f.addressee = pr.id) or (f.addressee = me and f.requester = pr.id))
        where lower(pr.username) = lower(p->>'to');
      if dest is null then raise exception 'Ce pseudo ne fait pas partie de tes amis'; end if;
    end if;
    insert into qd_transfers(sender, recipient, device, name, size)
      values (me, dest, p->>'device', left(p->>'name', 200), (p->>'size')::bigint) returning * into t;
    return to_jsonb(t);
  elsif act = 'update' then
    update qd_transfers set status = p->>'status',
        offer = coalesce(left(p->>'offer', 20000), offer), answer = coalesce(left(p->>'answer', 20000), answer)
      where id = (p->>'id')::uuid and created_at > now() - interval '1 hour' and (
        (recipient = me and device <> p->>'device' and ((status = 'wait' and p->>'status' in ('accepted', 'refused')) or (status = 'offered' and p->>'status' = 'answered')))
        or (sender = me and device = p->>'device' and status = 'accepted' and p->>'status' = 'offered'));
    if not found then raise exception 'Transfert introuvable'; end if;
    return '{}';
  end if;
  return jsonb_build_object('left', greatest(0, 3 - used), 'transfers', coalesce((
    select jsonb_agg(to_jsonb(x) || jsonb_build_object('from_name', pr.username, 'mine', x.sender = me and x.device = p->>'device'))
    from qd_transfers x join profiles pr on pr.id = x.sender
    where x.created_at > now() - interval '1 hour'
      and ((x.sender = me and x.device = p->>'device') or (x.recipient = me and x.device <> p->>'device'))), '[]'));
end $$;
revoke all on function public.qd_online(jsonb) from public, anon;
grant execute on function public.qd_online(jsonb) to authenticated;

