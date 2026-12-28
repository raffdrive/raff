-- What somebody should know without looking for it: the bell.

create table news (
  id         uuid primary key default uuidv7(),     -- the newest is the highest
  person_id  uuid not null references people,
  kind       text not null,                         -- see the list in news.rs
  node_id    uuid references nodes on delete cascade,
  by_id      uuid references people,                -- who did it. Nothing if it was Raff
  session_id uuid references sessions on delete cascade, -- the new device, which hears nothing about itself
  detail     jsonb not null default '{}',
  at         timestamptz not null default now(),
  seen_at    timestamptz
);
create index news_person on news (person_id, id desc);
create index news_unseen on news (person_id) where seen_at is null;
create index news_at on news (at); -- old ones are thrown away
create index news_node on news (node_id);
create index news_by on news (by_id);
create index news_session on news (session_id);

-- Is this device new?
create index actions_login on actions (person_id, at desc) where action = 'login';

create index contents_damaged on contents (id) where is_damaged;
