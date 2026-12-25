-- Transferts de cours entre les appareils d'un même compte
create table if not exists public.device_transfers (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null default auth.uid() references public.profiles(id) on delete cascade,
  name text not null check (char_length(name) <= 120),
  size bigint not null check (size between 1 and 20971520),
  path text not null unique default (auth.uid()::text || '/' || gen_random_uuid()::text),
  created_at timestamptz not null default now()
);
alter table public.device_transfers enable row level security;

drop policy if exists "device_transfers_own" on public.device_transfers;
create policy "device_transfers_own" on public.device_transfers for all to authenticated
  using (user_id = auth.uid())
  with check (user_id = auth.uid() and path like auth.uid()::text || '/%');

-- 5 transferts en attente au maximum
create or replace function public.device_transfers_limit() returns trigger language plpgsql security definer set search_path = public as $$
begin
  perform pg_advisory_xact_lock(hashtext(new.user_id::text));
  if (select count(*) from public.device_transfers where user_id = new.user_id) >= 5 then
    raise exception 'too many pending transfers';
  end if;
  return new;
end $$;
drop trigger if exists device_transfers_limit on public.device_transfers;
create trigger device_transfers_limit before insert on public.device_transfers
  for each row execute function public.device_transfers_limit();

insert into storage.buckets (id, name, public, file_size_limit) values ('course-sync', 'course-sync', false, 20971520)
  on conflict (id) do nothing;

drop policy if exists "course_sync_own" on storage.objects;
create policy "course_sync_own" on storage.objects for all to authenticated
  using (bucket_id = 'course-sync' and (storage.foldername(name))[1] = auth.uid()::text)
  with check (bucket_id = 'course-sync' and (storage.foldername(name))[1] = auth.uid()::text
    and exists (select 1 from public.device_transfers t where t.path = name and t.user_id = auth.uid()));
