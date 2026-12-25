create table sso_providers (
  id            uuid primary key default uuidv7(),
  name          text  not null,                     -- shown on the login button
  issuer        text  not null unique,              -- its address
  client_id     text  not null,
  client_secret bytea not null,                     -- encrypted
  new_people    boolean not null default false,     -- may it create people by itself?
  disabled_at   timestamptz,
  created_at    timestamptz not null default now()
);

-- Who somebody is at an SSO: its permanent ID, never the email. Emails change and get new owners.
create table sso_identities (
  provider_id uuid not null references sso_providers on delete cascade,
  subject     text not null,
  person_id   uuid not null references people,
  created_at  timestamptz not null default now(),
  primary key (provider_id, subject)
);
create index sso_identities_person on sso_identities (person_id);
