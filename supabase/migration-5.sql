-- =====================================================================
-- MIGRATION 5 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (captures d'écran des bugs + index pour accélérer le site)
-- =====================================================================

alter table public.bug_reports add column if not exists screenshot_path text;

-- bucket des captures (public en lecture : les noms de fichiers sont aléatoires et non listables)
insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values ('bug-screenshots', 'bug-screenshots', true, 5242880, array['image/png', 'image/jpeg', 'image/webp', 'image/gif'])
on conflict (id) do update
  set public = true, file_size_limit = 5242880, allowed_mime_types = array['image/png', 'image/jpeg', 'image/webp', 'image/gif'];

drop policy if exists "bug_screens_insert" on storage.objects;
create policy "bug_screens_insert" on storage.objects for insert to anon, authenticated
  with check (bucket_id = 'bug-screenshots');

drop policy if exists "bug_screens_delete" on storage.objects;
create policy "bug_screens_delete" on storage.objects for delete to authenticated
  using (bucket_id = 'bug-screenshots' and public.is_staff());

-- index
create index if not exists bug_reports_status_idx on public.bug_reports (status, created_at desc);
create index if not exists feature_requests_user_idx on public.feature_requests (user_id);
create index if not exists feature_votes_user_idx on public.feature_votes (user_id);
create index if not exists feature_votes_feature_idx on public.feature_votes (feature_id);
create index if not exists help_posts_status_idx on public.help_posts (status, created_at desc);
create index if not exists help_comments_user_idx on public.help_comments (user_id) where is_solution;
create index if not exists help_hearts_target_idx on public.help_hearts (target_id);
create index if not exists news_hearts_news_idx on public.news_hearts (news_id);
create index if not exists news_hearts_user_idx on public.news_hearts (user_id);
create index if not exists friendships_requester_idx on public.friendships (requester);
create index if not exists friendships_addressee_idx on public.friendships (addressee);
create index if not exists reports_target_idx on public.reports (target_type, target_id);
create index if not exists reports_reporter_idx on public.reports (reporter_id);
create index if not exists profiles_role_idx on public.profiles (role);
create index if not exists profiles_created_idx on public.profiles (created_at);
create index if not exists news_published_idx on public.news (is_published, published_at desc);



