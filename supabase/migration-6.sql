-- =====================================================================
-- MIGRATION 6 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (notes d'équipe sur les idées + statistiques de profil)
-- =====================================================================

-- note de l'équipe sur une idée : visible uniquement par l'auteur de l'idée et par le staff
create table if not exists public.idea_notes (
  feature_id uuid primary key references public.feature_requests(id) on delete cascade,
  note text not null,
  updated_by uuid references public.profiles(id) on delete set null,
  updated_at timestamptz not null default now()
);
alter table public.idea_notes enable row level security;

drop policy if exists "idea_notes_select" on public.idea_notes;
create policy "idea_notes_select" on public.idea_notes for select
  using (public.is_staff() or exists (select 1 from public.feature_requests f where f.id = feature_id and f.user_id = auth.uid()));

drop policy if exists "idea_notes_write" on public.idea_notes;
create policy "idea_notes_write" on public.idea_notes for all
  using (public.is_staff()) with check (public.is_staff());

grant select, insert, update, delete on public.idea_notes to authenticated;

-- statistiques publiques d'un membre
create or replace function public.user_stats(uid uuid)
returns jsonb
language sql stable security definer set search_path = public
as $$
  select jsonb_build_object(
    'bugs_reported',   (select count(*) from public.bug_reports where user_id = uid),
    'bugs_resolved',   (select count(*) from public.bug_reports where user_id = uid and status = 'resolved'),
    'ideas_proposed',  (select count(*) from public.feature_requests where user_id = uid),
    'ideas_accepted',  (select count(*) from public.feature_requests where user_id = uid and status in ('planned', 'in_progress', 'completed')),
    'ideas_completed', (select count(*) from public.feature_requests where user_id = uid and status = 'completed'),
    'votes_cast',      (select count(*) from public.feature_votes where user_id = uid),
    'hearts_given',    (select count(*) from public.news_hearts where user_id = uid),
    'help_posts',      (select count(*) from public.help_posts where user_id = uid),
    'help_comments',   (select count(*) from public.help_comments where user_id = uid),
    'help_solutions',  (select count(*) from public.help_comments where user_id = uid and is_solution),
    'news_posted',     (select count(*) from public.news where author_id = uid and is_published)
  );
$$;
grant execute on function public.user_stats(uuid) to anon, authenticated;



