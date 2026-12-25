-- A link that lets somebody in who has no password yet, or who forgot it. One per person.
create table invitations (
  person_id  uuid primary key references people,
  key_hash   bytea not null unique,                 -- fingerprint of the key in the link
  expires_at timestamptz not null
);
create index invitations_expires on invitations (expires_at);

-- Finds people by any part of their name or email. Comes with Postgres.
create extension if not exists pg_trgm;
create index people_search on people using gin ((name || ' ' || email) gin_trgm_ops);
create index people_admins on people (is_admin, id) where disabled_at is null;
