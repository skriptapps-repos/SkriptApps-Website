-- =====================================================================
-- MIGRATION 8 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (e-mails automatiques vers tous les admins et modérateurs, sans liste à tenir à jour)
-- =====================================================================

-- coffre à secrets : aucune lecture possible via l'API (RLS activée sans règle, aucun droit accordé)
create table if not exists public.app_secrets (
  name text primary key,
  value text not null
);
alter table public.app_secrets enable row level security;
revoke all on public.app_secrets from anon, authenticated;

-- adresses du staff, accessibles uniquement avec le secret partagé avec le serveur du site
create or replace function public.staff_emails(secret text, only_admins boolean default false)
returns table (email text)
language sql stable security definer set search_path = public
as $$
  select p.email
  from public.profiles p
  where p.email is not null
    and p.role = any (case when only_admins then array['admin'] else array['admin', 'moderator'] end)
    and not (p.ban_permanent or (p.banned_until is not null and p.banned_until > now()))
    and exists (select 1 from public.app_secrets s where s.name = 'mail_secret' and s.value = secret);
$$;
grant execute on function public.staff_emails(text, boolean) to anon, authenticated;

-- ---------------------------------------------------------------------
-- À FAIRE ENSUITE (une seule fois) : enregistrer le secret.
-- Remplace LA_MEME_VALEUR_QUE_CRON_SECRET par la valeur EXACTE de la variable CRON_SECRET de Vercel,
-- puis exécute cette commande :
--
--   insert into public.app_secrets (name, value) values ('mail_secret', 'LA_MEME_VALEUR_QUE_CRON_SECRET')
--   on conflict (name) do update set value = excluded.value;
-- ---------------------------------------------------------------------



