-- For whoever lost the phone with the 6-digit codes. Each works once and is gone.
create table recovery_codes (
  person_id uuid  not null references people,
  code_hash bytea not null,
  primary key (person_id, code_hash)
);

create table passkeys (
  id            uuid primary key default uuidv7(),
  person_id     uuid  not null references people,
  credential_id bytea not null unique,              -- the name the browser gave it
  data          jsonb not null,                     -- public key and counter, as webauthn-rs writes it
  name          text  not null,                     -- where it was made: "Chrome on Linux"
  created_at    timestamptz not null default now(),
  last_used_at  timestamptz
);
create index passkeys_person on passkeys (person_id);
