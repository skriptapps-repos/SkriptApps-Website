-- Connexion des applications par code à 6 chiffres
create table if not exists public.app_login_codes (
  code text primary key,
  user_id uuid not null references auth.users(id) on delete cascade,
  app text not null,
  expires_at timestamptz not null default now() + interval '5 minutes'
);
create table if not exists public.app_login_failures (ip text not null, at timestamptz not null default now());
-- Aucune règle : seules les fonctions ci-dessous (clé service_role) accèdent à ces tables
alter table public.app_login_codes enable row level security;
alter table public.app_login_failures enable row level security;

create or replace function public.create_app_code(p_user uuid, p_app text) returns text
language plpgsql security definer set search_path = public as $$
declare c text;
begin
  delete from app_login_codes where expires_at < now() or (user_id = p_user and app = p_app);
  loop
    c := lpad((('x' || substr(replace(gen_random_uuid()::text, '-', ''), 1, 8))::bit(32)::bigint % 1000000)::text, 6, '0');
    insert into app_login_codes(code, user_id, app) values (c, p_user, p_app) on conflict do nothing;
    if found then return c; end if;
  end loop;
end $$;

create or replace function public.redeem_app_code(p_app text, p_code text, p_ip text) returns uuid
language plpgsql security definer set search_path = public as $$
declare u uuid;
begin
  delete from app_login_failures where at < now() - interval '10 minutes';
  -- Anti force brute : 10 essais ratés par adresse, 200 au total, sur 10 minutes
  if (select count(*) from app_login_failures where ip = p_ip) >= 10
     or (select count(*) from app_login_failures) >= 200 then return null; end if;
  delete from app_login_codes c where c.code = p_code and c.app = p_app and c.expires_at > now()
    and not exists (select 1 from profiles p where p.id = c.user_id and (p.ban_permanent or p.banned_until > now()))
    returning c.user_id into u;
  if u is null then insert into app_login_failures(ip) values (p_ip); end if;
  return u;
end $$;

revoke all on function public.create_app_code(uuid, text), public.redeem_app_code(text, text, text) from public, anon, authenticated;
grant execute on function public.create_app_code(uuid, text), public.redeem_app_code(text, text, text) to service_role;

