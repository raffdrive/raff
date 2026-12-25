-- Kinds of things are plain text and not Postgres types, so that an older Raff can still read the
-- rows of a newer one.

-- One row per person. Removed people stay here, switched off, because old versions still name them.
create table people (
  id          uuid primary key default uuidv7(),
  name        text not null,
  email       text not null,
  is_admin    boolean not null default false,
  disabled_at timestamptz,
  created_at  timestamptz not null default now()
);
create unique index people_email on people (lower(email)) where disabled_at is null;

-- Kept apart from people, so listing people can never show a secret by mistake.
create table person_secrets (
  person_id      uuid primary key references people,
  password_hash  text,                              -- argon2, empty if they only use SSO
  totp_secret    bytea,                             -- encrypted
  totp_last_step bigint,                            -- a 6-digit code works only once
  changed_at     timestamptz not null default now()
);

-- A login that is half done: SSO started, passkey asked. Lives a few minutes.
create table login_steps (
  key_hash   bytea primary key,
  data       jsonb not null,
  expires_at timestamptz not null
);
create index login_steps_expires on login_steps (expires_at);

-- One row per logged-in device, WebDAV passwords included.
create table sessions (
  id           uuid primary key default uuidv7(),
  person_id    uuid  not null references people,
  key_hash     bytea not null unique,               -- fingerprint of the key, never the key
  kind         text not null,                       -- web, android or webdav
  method       text not null,                       -- password, passkey or sso
  name         text not null,                       -- "Chrome on Linux"
  user_agent   text not null default '',
  first_ip     inet not null,
  last_ip      inet not null,
  created_at   timestamptz not null default now(),
  confirmed_at timestamptz not null default now(),  -- last time the login was proven again
  last_used_at timestamptz not null default now(),  -- written at most once an hour
  ends_at      timestamptz not null                 -- moves on with every use; cancelled means now
);
create index sessions_person on sessions (person_id, ends_at);
create index sessions_ends on sessions (ends_at);

-- Who did what. One part per month, so old months can go in one step. Lines are never changed.
create table actions (
  at         timestamptz not null default now(),
  id         uuid not null default uuidv7(),
  person_id  uuid,                                  -- who did it, empty if nobody was logged in
  session_id uuid,
  action     text not null,                         -- see the list in actions.rs
  ip         inet,
  detail     jsonb not null default '{}',           -- for example the name at that moment
  primary key (at, id)
) partition by range (at);
create index actions_person on actions (person_id, at desc);

-- Makes the parts for this month and the next two. Raff calls it at every start and once a day.
create function make_room_for_actions() returns void language plpgsql as $$
declare
  month timestamp; -- always UTC, whatever the server is set to
  part text;
begin
  perform pg_advisory_xact_lock(hashtext('make_room_for_actions')); -- one server at a time
  for month in
    select date_trunc('month', now() at time zone 'utc') + n * interval '1 month'
    from generate_series(0, 2) n
  loop
    part := 'actions_' || to_char(month, 'YYYY_MM');
    if to_regclass(part) is null then
      -- In two steps, because "partition of" would make every login wait for a running backup.
      execute format('create table %I (like actions including defaults including indexes)', part);
      execute format(
        'alter table actions attach partition %I for values from (%L) to (%L)',
        part, month at time zone 'utc', (month + interval '1 month') at time zone 'utc'
      );
    end if;
  end loop;
end $$;

-- Settings of this Raff, one line each.
create table settings (
  name       text primary key,
  value      jsonb not null,
  changed_at timestamptz not null default now()
);
