-- Finds people who are switched off by their email.
create index people_off on people (lower(email)) where disabled_at is not null;
