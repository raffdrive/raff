-- A file or folder that a program is changing right now, so nobody else writes over it. The program
-- renews its line every few minutes. If it crashes, the line is over soon.
create table locks (
  id        uuid primary key default uuidv7(),      -- the program shows it when it saves
  node_id   uuid not null references nodes on delete cascade,
  person_id uuid not null references people,
  owner     text not null default '',               -- what the program says about itself, as XML
  is_shared boolean not null,                       -- others may lock it too, but only like this
  is_deep   boolean not null,                       -- with everything in the folder
  ends_at   timestamptz not null
);
create index locks_node on locks (node_id);
create index locks_person on locks (person_id);
create index locks_ends on locks (ends_at);
