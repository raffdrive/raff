-- What is inside the files. A helper looks at each content once, for its words and small pictures.
-- Those are not in the database: Raff can make them again at any time.

alter table contents
  add column looked    text,                            -- done or failed. Empty: nobody has looked inside yet
  add column look_note text,                            -- what went wrong
  add column has_small boolean not null default false,  -- there is a picture of it for a list
  add column has_large boolean not null default false;  -- and one for the whole screen
create index contents_not_looked on contents (id) where looked is null and not is_damaged;
create index contents_not_looked_in on contents (drive_id) where looked is null and not is_damaged;
create index contents_look_failed on contents (id) where looked = 'failed';
create index contents_hash on contents (hash);          -- the same bytes in all drives share their pictures

-- Contents that are gone. Their words and pictures go next.
create table forgotten_contents (
  id       bigint generated always as identity primary key,
  drive_id uuid  not null,
  hash     bytea not null
);

create or replace view items as
  select n.id, n.drive_id, n.parent_id, n.kind, n.name, n.bytes, n.changed_at, c.scan,
    (select p.name from people p where p.id = n.changed_by) as changed_by,
    (select count(*) from access a where a.node_id = n.id and a.level < 40) as shared_with,
    exists (select from links l where l.node_id = n.id
      and (l.expires_at is null or l.expires_at > now()) and is_alive(l)) as has_link,
    n.version_id, coalesce(c.has_small, false) as has_small, coalesce(c.has_large, false) as has_large
  from nodes n
  left join versions v on v.id = n.version_id
  left join contents c on c.id = v.content_id
  where n.trashed_at is null;
