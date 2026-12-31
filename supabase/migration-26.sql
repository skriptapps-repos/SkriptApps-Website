-- 4.10 : envoi de cours (vers ses appareils et entre amis) refusé à chaque fois.
-- Dans les règles des migrations 21 et 22, « t.path = name » comparait le chemin au NOM DU COURS
-- (colonne « name » de la table de transfert) et non au nom du fichier envoyé. Ici, tout est qualifié.
drop policy if exists "course_sync_own" on storage.objects;
create policy "course_sync_own" on storage.objects for all to authenticated
  using (bucket_id = 'course-sync' and (storage.foldername(storage.objects.name))[1] = auth.uid()::text)
  with check (bucket_id = 'course-sync' and (storage.foldername(storage.objects.name))[1] = auth.uid()::text
    and exists (select 1 from public.device_transfers t where t.path = storage.objects.name and t.user_id = auth.uid()));

drop policy if exists "ct_upload" on storage.objects;
create policy "ct_upload" on storage.objects for insert to authenticated with check (bucket_id = 'course-transfers'
  and exists (select 1 from public.course_transfers t where t.path = storage.objects.name and t.sender_id = auth.uid()));
drop policy if exists "ct_read" on storage.objects;
create policy "ct_read" on storage.objects for select to authenticated using (bucket_id = 'course-transfers'
  and exists (select 1 from public.course_transfers t where t.path = storage.objects.name and auth.uid() in (t.sender_id, t.recipient_id)));
drop policy if exists "ct_remove" on storage.objects;
create policy "ct_remove" on storage.objects for delete to authenticated using (bucket_id = 'course-transfers'
  and exists (select 1 from public.course_transfers t where t.path = storage.objects.name and auth.uid() in (t.sender_id, t.recipient_id)));

-- 4.10 : une idée fermée (Terminé ou Refusé) ne reçoit plus de vote et n'est plus épinglée.
-- Le site le vérifie déjà ; ces règles l'imposent aussi à un appel direct à la base.
drop policy if exists "votes_idee_ouverte_ajout" on public.feature_votes;
create policy "votes_idee_ouverte_ajout" on public.feature_votes as restrictive for insert to authenticated
  with check (exists (select 1 from public.feature_requests f where f.id = feature_votes.feature_id and f.status not in ('completed', 'declined')));
drop policy if exists "votes_idee_ouverte_modif" on public.feature_votes;
create policy "votes_idee_ouverte_modif" on public.feature_votes as restrictive for update to authenticated
  using (exists (select 1 from public.feature_requests f where f.id = feature_votes.feature_id and f.status not in ('completed', 'declined')));
drop policy if exists "votes_idee_ouverte_retrait" on public.feature_votes;
create policy "votes_idee_ouverte_retrait" on public.feature_votes as restrictive for delete to authenticated
  using (exists (select 1 from public.feature_requests f where f.id = feature_votes.feature_id and f.status not in ('completed', 'declined')));
update public.feature_requests set pinned_at = null where status in ('completed', 'declined') and pinned_at is not null;
