-- Scans and photos can have writing on them. If an admin wants that, a helper reads it when there is
-- nothing else to do.
alter table contents add column may_have_writing boolean not null default false;
update contents set may_have_writing = true where looked = 'done' and file_kind = 'picture';
create index contents_may_have_writing on contents (id)
  where may_have_writing and looked = 'done' and not is_damaged;
