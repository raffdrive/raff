-- Everybody's own words on files and folders. Nobody else sees them.

create table tags (
  id         uuid primary key default uuidv7(),
  person_id  uuid not null references people,
  name       text not null,
  created_at timestamptz not null default now()
);
create unique index tags_name on tags (person_id, lower(name));

create table node_tags (
  person_id uuid not null,                          -- the one of the tag, to find all of a line at once
  node_id   uuid not null references nodes on delete cascade,
  tag_id    uuid not null references tags on delete cascade,
  at        timestamptz not null default now(),
  primary key (person_id, node_id, tag_id)
);
create index node_tags_node on node_tags (node_id);
create index node_tags_tag on node_tags (tag_id, at desc);

create function tags_of(who uuid, node uuid) returns uuid[]
language sql stable parallel safe as $$
  select array(select t.id from node_tags nt join tags t on t.id = nt.tag_id
    where nt.person_id = who and nt.node_id = node order by t.name collate by_name, t.id)
$$;
