-- Files and folders, and who may open them.

create extension if not exists pg_trgm;    -- search by any part of a name
create extension if not exists btree_gin;  -- the same, inside one drive only

-- "Photo 2" comes before "Photo 10", and big letters do not matter.
create collation by_name (provider = icu, locale = 'und-u-kn');

create table groups (
  id         uuid primary key default uuidv7(),
  name       text not null,
  created_at timestamptz not null default now()
);
create unique index groups_name on groups (lower(name));

create table group_members (
  group_id  uuid not null references groups on delete cascade,
  person_id uuid not null references people,
  primary key (person_id, group_id)
);
create index group_members_group on group_members (group_id);

-- Everybody has one personal drive. All others are shared: they belong to nobody, so files stay
-- when somebody leaves.
create table drives (
  id          uuid primary key default uuidv7(),
  person_id   uuid unique references people,        -- whose personal drive it is
  name        text not null default '',             -- of a shared drive
  limit_bytes bigint,                               -- empty: what the settings say for everybody
  created_at  timestamptz not null default now()
);
create index drives_shared on drives using gin (name gin_trgm_ops) where person_id is null;

-- Used space, spread over 16 rows per drive, so uploads at the same time do not wait for each other.
create table drive_usage (
  drive_id uuid     not null references drives on delete cascade,
  slot     smallint not null check (slot between 0 and 15),
  bytes    bigint   not null default 0,
  primary key (drive_id, slot)
);

-- One real file on the disk: a tar with many small files, or one big file alone. It is written
-- once and never changed. The line comes before the file, so nothing on the disk is ever unknown.
create table stored_files (
  id         bigint generated always as identity primary key,
  path       text   not null unique,                -- in the folder "files"
  bytes      bigint not null default 0,
  created_at timestamptz not null default now(),
  saved_at   timestamptz,                           -- empty while it is still arriving
  removed_at timestamptz,                           -- nobody needs it any more. It leaves the disk a week later
  has_holes  boolean not null default false,        -- much of it is not needed any more, so the rest moves to a new one
  checked_at timestamptz not null default now()     -- the last time that all of it was read again
);
create index stored_files_arriving on stored_files (created_at) where saved_at is null;
create index stored_files_removed on stored_files (removed_at) where removed_at is not null;
create index stored_files_holes on stored_files (id) where has_holes and removed_at is null;
create index stored_files_small on stored_files (saved_at)
  where bytes < 1048576 and removed_at is null;     -- many of them become one
create index stored_files_checked on stored_files (checked_at) where removed_at is null;

-- The bytes of a file. The same bytes twice in a drive are stored once.
create table contents (
  id             bigint generated always as identity primary key,
  drive_id       uuid   not null references drives,
  hash           bytea  not null check (octet_length(hash) = 32), -- SHA-256
  bytes          bigint not null,
  stored_file_id bigint not null references stored_files,
  position       bigint not null default 0,         -- where it starts in the stored file
  is_damaged     boolean not null default false,    -- the disk lost it. Until it is copied back, or uploaded again
  scan           text,                              -- clean, infected or not_scannable. Empty: no virus scanner has seen it
  scanned_at     timestamptz,
  unique (drive_id, hash)
);
create index contents_stored_file on contents (stored_file_id);
create index contents_unscanned on contents (id) where scan is null and not is_damaged;

-- Files and folders. Every drive has one top folder, without a parent and without a name.
create table nodes (
  id         uuid primary key default uuidv7(),
  drive_id   uuid   not null references drives,
  parent_id  uuid   references nodes,
  kind       text   not null,                       -- folder or file
  name       text   not null,
  bytes      bigint not null default 0,             -- of the newest version, for fast lists
  version_id uuid,                                  -- the newest version, empty for folders
  created_at timestamptz not null default now(),
  changed_at timestamptz not null default now(),    -- of a file: when it was changed on the device it comes from
  changed_by uuid,                                  -- a person. People are never deleted, so this needs no check
  trashed_at timestamptz,                           -- only on the thing itself, not on everything inside
  trashed_by uuid
);
create unique index nodes_name_once on nodes (parent_id, name collate "C") where trashed_at is null;
create unique index nodes_top on nodes (drive_id) where parent_id is null;
create index nodes_parent on nodes (parent_id);
create index nodes_list on nodes (parent_id, (kind = 'file'), name collate by_name, id)
  where trashed_at is null; -- folders first
create index nodes_trash on nodes (drive_id, trashed_at) where trashed_at is not null;
create index nodes_old_trash on nodes (trashed_at) where trashed_at is not null;
create index nodes_name_search on nodes using gin (drive_id, name gin_trgm_ops);

create table versions (
  id          uuid primary key default uuidv7(),
  node_id     uuid   not null references nodes,
  content_id  bigint not null references contents,
  changed_at  timestamptz not null,                 -- when it was changed on the device it comes from
  created_at  timestamptz not null default now(),
  created_by  uuid,
  replaced_at timestamptz                           -- a newer one is there. It goes when that is long ago
);
create index versions_node on versions (node_id, created_at desc);
create index versions_content on versions (content_id);
create index versions_replaced on versions (replaced_at) where replaced_at is not null;
alter table nodes add foreign key (version_id) references versions deferrable initially deferred;
create index nodes_version on nodes (version_id);

-- A big upload that is still running, or can be continued.
create table uploads (
  id             uuid primary key default uuidv7(),
  person_id      uuid   not null references people,
  drive_id       uuid   not null references drives, -- where its bytes count from the beginning
  folder_id      uuid   not null references nodes on delete cascade,
  path           text   not null,                   -- below the folder, such as "Trip/Day 1/boat.mp4"
  changed_at     timestamptz,
  if_exists      text   not null,                   -- see saving.rs
  bytes_total    bigint not null,
  bytes_here     bigint not null default 0,         -- really on the disk
  hash_state     bytea  not null default '',        -- to go on with the fingerprint
  stored_file_id bigint references stored_files,    -- empty when it is done
  node_id        uuid,                              -- the file it became. Stays here for a while, for whoever did not hear that it is done
  used_at        timestamptz not null default now()
);
create index uploads_person on uploads (person_id);
create index uploads_drive on uploads (drive_id);
create index uploads_folder on uploads (folder_id);
create index uploads_stored_file on uploads (stored_file_id);
create index uploads_used on uploads (used_at);

-- The only table that decides who may open what. A line counts for everything below it. The owner
-- of a drive, or the members of a shared one, simply have a line on its top folder.
create table access (
  id         uuid primary key default uuidv7(),
  node_id    uuid not null references nodes on delete cascade,
  person_id  uuid references people,
  group_id   uuid references groups on delete cascade,
  level      smallint not null,                     -- 10 view, 20 edit, 30 manage, 40 owner
  created_by uuid,
  created_at timestamptz not null default now(),
  check (num_nonnulls(person_id, group_id) = 1),
  unique nulls not distinct (node_id, person_id, group_id)
);
create index access_person on access (person_id);
create index access_group on access (group_id);

-- "Never delete this", for legal cases. Stronger than everything that deletes, and while a line is
-- here the database itself refuses to delete its node.
create table keeps (
  id         uuid primary key default uuidv7(),
  node_id    uuid not null references nodes,        -- the top folder means the whole drive
  reason     text not null,
  created_by uuid not null,
  created_at timestamptz not null default now()
);
create index keeps_node on keeps (node_id);

-- RULE 1: a file or folder and everything above it. Empty if any of them is in the trash.
create function path_up(start uuid) returns table (id uuid, depth int)
language sql stable parallel safe as $$
  with recursive up as (
    select n.id, n.parent_id, n.trashed_at, 0 as depth from nodes n where n.id = start
    union all
    select n.id, n.parent_id, n.trashed_at, up.depth + 1 from up join nodes n on n.id = up.parent_id
    where up.depth < 101 -- a file in the deepest folder. A damaged tree can never go on for ever
  )
  select up.id, up.depth from up
  where not exists (select 1 from up t where t.trashed_at is not null)
$$;

-- RULE 2: what may this person do here? The highest level on the way up. Empty means nothing.
create function access_of(who uuid, start uuid) returns smallint
language sql stable parallel safe as $$
  select max(here.level)
  from path_up(start) p
  cross join lateral (
    select a.level
    from access a
    where a.node_id = p.id
      and (a.person_id = who
        or exists (select 1 from group_members m where m.person_id = who and m.group_id = a.group_id))
    offset 0 -- keeps Postgres looking up one folder at a time
  ) here
$$;

-- The same as RULE 1, but the trash does not matter.
create function way_up(start uuid) returns table (id uuid)
language sql stable parallel safe as $$
  with recursive up as (
    select n.id, n.parent_id, 0 as depth from nodes n where n.id = start
    union all
    select n.id, n.parent_id, up.depth + 1 from up join nodes n on n.id = up.parent_id
    where up.depth < 101
  )
  select up.id from up
$$;

-- RULE 3: may this never be deleted, and which lines say so? Also asks for what is in the trash.
create function kept_by(start uuid) returns setof uuid
language sql stable parallel safe as $$
  select k.id from way_up(start) up join keeps k on k.node_id = up.id
$$;

create function is_kept(start uuid) returns boolean
language sql stable parallel safe as $$ select exists (select kept_by(start)) $$;

-- What changed, for open websites and phones. Kept for 90 days. Two saves may finish in another
-- order than they began, so only lines older than every save in progress are handed out.
create table changes (
  tx       xid8   not null default pg_current_xact_id(), -- the save it belongs to
  id       bigint generated always as identity,
  drive_id uuid   not null,
  node_id  uuid   not null,
  kind     text   not null,                         -- see changes.rs
  from_id  uuid,                                    -- the folder it left. Whoever saw it there has to hear about it
  at       timestamptz not null default now(),
  primary key (tx, id)
);
create index changes_drive on changes (drive_id, tx, id);
create index changes_at on changes using brin (at);

-- Something closed for this person, or they came into a group. Then their devices load everything
-- again. The database writes it down by itself, whatever it was that closed something.
create table access_changes (
  person_id uuid primary key references people,
  tx        xid8 not null                           -- the last save that did this
);
create function access_changed() returns trigger
language plpgsql as $$
begin
  insert into access_changes (person_id, tx)
    select person_id, pg_current_xact_id() from (
      select person_id from changed where person_id is not null
      union
      select m.person_id from changed join group_members m using (group_id)
      where changed.person_id is null
    ) who
    order by person_id
    on conflict (person_id) do update set tx = greatest(access_changes.tx, excluded.tx);
  return null;
end $$;
create trigger access_taken after delete on access
  referencing old table as changed for each statement execute function access_changed();
create trigger group_joined after insert on group_members
  referencing new table as changed for each statement execute function access_changed();
create trigger group_left after delete on group_members
  referencing old table as changed for each statement execute function access_changed();

alter table actions add column drive_id uuid;
alter table actions add column node_id uuid;
create index actions_node on actions (node_id, at desc) where node_id is not null;
