-- =====================================================================
-- MIGRATION 3 : à exécuter UNE FOIS dans Supabase > SQL Editor > Run
-- (permet à un admin de supprimer des rapports de bugs)
-- =====================================================================
drop policy if exists "bugs_delete_admin" on public.bug_reports;
create policy "bugs_delete_admin" on public.bug_reports for delete
  using (public.is_admin());

grant delete on public.bug_reports to authenticated;



