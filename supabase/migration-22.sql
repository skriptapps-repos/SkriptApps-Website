-- Envoi de cours entre amis
create or replace function public.user_banned(uid uuid) returns boolean language sql stable security definer set search_path = public
as $$ select exists (select 1 from public.profiles where id = uid and (ban_permanent or banned_until > now())); $$;

create or replace function public.can_share(other uuid) returns boolean language sql stable security definer set search_path = public
as $$ select not public.user_banned(auth.uid()) and not public.user_banned(other) and exists (
  select 1 from public.friendships where status = 'accepted'
  and ((requester = auth.uid() and addressee = other) or (addressee = auth.uid() and requester = other))); $$;

create or replace function public.my_friends() returns table (id uuid, username text) language sql stable security definer set search_path = public
as $$ select p.id, p.username::text from public.friendships f
  join public.profiles p on p.id = case when f.requester = auth.uid() then f.addressee else f.requester end
  where f.status = 'accepted' and auth.uid() in (f.requester, f.addressee) order by 2; $$;

create table if not exists public.course_transfers (
  id uuid primary key default gen_random_uuid(),
  sender_id uuid not null default auth.uid() references public.profiles(id) on delete cascade,
  recipient_id uuid not null references public.profiles(id) on delete cascade,
  name text not null check (char_length(name) <= 120),
  size bigint not null check (size between 1 and 20971520),
  path text not null unique default (auth.uid()::text || '/' || gen_random_uuid()::text),
  created_at timestamptz not null default now()
);
alter table public.course_transfers enable row level security;
drop policy if exists "ct_insert" on public.course_transfers;
create policy "ct_insert" on public.course_transfers for insert to authenticated
  with check (sender_id = auth.uid() and public.can_share(recipient_id) and path like auth.uid()::text || '/%');
drop policy if exists "ct_select" on public.course_transfers;
create policy "ct_select" on public.course_transfers for select to authenticated using (auth.uid() in (sender_id, recipient_id));
drop policy if exists "ct_delete" on public.course_transfers;
create policy "ct_delete" on public.course_transfers for delete to authenticated using (auth.uid() in (sender_id, recipient_id));

create or replace function public.course_transfers_limit() returns trigger language plpgsql security definer set search_path = public as $$
begin
  perform pg_advisory_xact_lock(hashtext(new.sender_id::text));
  if (select count(*) from public.course_transfers where sender_id = new.sender_id) >= 5 then raise exception 'too many pending transfers'; end if;
  return new;
end $$;
drop trigger if exists course_transfers_limit on public.course_transfers;
create trigger course_transfers_limit before insert on public.course_transfers for each row execute function public.course_transfers_limit();

insert into storage.buckets (id, name, public, file_size_limit) values ('course-transfers', 'course-transfers', false, 20971520) on conflict (id) do nothing;
drop policy if exists "ct_upload" on storage.objects;
create policy "ct_upload" on storage.objects for insert to authenticated with check (bucket_id = 'course-transfers'
  and exists (select 1 from public.course_transfers t where t.path = name and t.sender_id = auth.uid()));
drop policy if exists "ct_read" on storage.objects;
create policy "ct_read" on storage.objects for select to authenticated using (bucket_id = 'course-transfers'
  and exists (select 1 from public.course_transfers t where t.path = name and auth.uid() in (t.sender_id, t.recipient_id)));
drop policy if exists "ct_remove" on storage.objects;
create policy "ct_remove" on storage.objects for delete to authenticated using (bucket_id = 'course-transfers'
  and exists (select 1 from public.course_transfers t where t.path = name and auth.uid() in (t.sender_id, t.recipient_id)));
