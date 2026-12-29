-- Searches that somebody keeps under a name. What they find is looked up again every time.
create table saved_searches (
  id         uuid primary key default uuidv7(),
  person_id  uuid not null references people,
  name       text not null,
  filters    text not null,                         -- as in the address of the website: type=pdf&date=last-7-days
  created_at timestamptz not null default now()
);
create index saved_searches_person on saved_searches (person_id, name collate by_name);
