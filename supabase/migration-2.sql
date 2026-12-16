-- =====================================================================
-- MIGRATION 2 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (délai de 7 jours après refus, révocation du titre bêta, bugs bêta)
-- =====================================================================

alter table public.profiles add column if not exists beta_rejected_at timestamptz;

alter table public.bug_reports add column if not exists channel text not null default 'stable';
alter table public.bug_reports drop constraint if exists bug_reports_channel_check;
alter table public.bug_reports add constraint bug_reports_channel_check check (channel in ('stable', 'beta'));

create or replace function public.profiles_guard()
returns trigger
language plpgsql security definer set search_path = public
as $$
begin
  -- admin, ou requête sans utilisateur (éditeur SQL) : tout est permis
  if auth.uid() is null or public.is_admin() then
    return new;
  end if;

  new.id := old.id;
  new.email := old.email;
  new.badge_title := old.badge_title;
  new.created_at := old.created_at;
  new.beta_rejected_at := old.beta_rejected_at;

  -- révocation volontaire du titre de bêta-testeur
  if old.role = 'beta' and new.role = 'user' then
    new.beta_status := 'none';
    return new;
  end if;
  new.role := old.role;

  -- candidature : 'none' -> 'pending', ou 'rejected' -> 'pending' sept jours après le refus
  if old.beta_status = 'none' and new.beta_status = 'pending' then
    null;
  elsif old.beta_status = 'rejected' and new.beta_status = 'pending'
        and (old.beta_rejected_at is null or old.beta_rejected_at <= now() - interval '7 days') then
    null;
  else
    new.beta_status := old.beta_status;
  end if;

  return new;
end;
$$;



