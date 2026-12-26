-- What the website shows besides folders: what is starred, what was opened last, and links for
-- people without an account.

create table person_nodes (
  person_id  uuid not null references people,
  node_id    uuid not null references nodes on delete cascade,
  starred_at timestamptz,
  opened_at  timestamptz,
  primary key (person_id, node_id)
);
create index person_nodes_node on person_nodes (node_id);
create index person_nodes_opened on person_nodes (person_id, opened_at);
create index person_nodes_old on person_nodes (opened_at) where starred_at is null;

-- Opens a file or folder for everybody who has the link, to look and to download. It never opens
-- more than the person who made it may share right now.
create table links (
  node_id       uuid primary key references nodes on delete cascade,
  id            uuid  not null unique default uuidv7(),
  key_hash      bytea not null unique,              -- to find it
  key_locked    bytea not null,                     -- to show it again to those who manage the file
  password_hash text,
  created_by    uuid not null references people,
  created_at    timestamptz not null default now(),
  expires_at    timestamptz
);
create index links_person on links (created_by);

-- Somebody who left, or lost the right to share this, leaves no open door behind.
create function is_alive(link links) returns boolean
language sql stable parallel safe as $$
  select exists (select from people p where p.id = link.created_by and p.disabled_at is null)
    and coalesce(access_of(link.created_by, link.node_id) >= 30, false)
$$;

-- A file or folder as a line in a list.
create view items as
  select n.id, n.drive_id, n.parent_id, n.kind, n.name, n.bytes, n.changed_at, c.scan,
    (select p.name from people p where p.id = n.changed_by) as changed_by,
    (select count(*) from access a where a.node_id = n.id and a.level < 40) as shared_with,
    exists (select from links l where l.node_id = n.id
      and (l.expires_at is null or l.expires_at > now()) and is_alive(l)) as has_link
  from nodes n
  left join versions v on v.id = n.version_id
  left join contents c on c.id = v.content_id
  where n.trashed_at is null;

-- To find a group by any part of its name, when sharing.
create index groups_search on groups using gin (name gin_trgm_ops);
