-- =====================================================================
-- MIGRATION 11 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (nouvelle restriction : nouveaux sujets d'aide)
-- =====================================================================
insert into public.site_settings (key) values ('lock_help') on conflict (key) do nothing;

drop policy if exists "help_posts_insert" on public.help_posts;
create policy "help_posts_insert" on public.help_posts for insert
  with check (user_id = auth.uid() and not public.is_banned() and not public.is_locked('lock_help'));



