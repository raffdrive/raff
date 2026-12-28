-- News on a device that does not have Raff open.

create table pushes (
  session_id   uuid primary key references sessions on delete cascade,
  endpoint     text not null,       -- where the push service of the browser or phone takes messages
  key          bytea not null,      -- only this device can open what is locked with it
  auth         bytea not null,
  last_news    uuid not null default uuidv7(), -- it got everything up to here
  paused_until timestamptz not null default now()
);
create index pushes_paused on pushes (paused_until);
create index pushes_endpoint on pushes (md5(endpoint));

create index news_unseen_at on news (at) where seen_at is null;
