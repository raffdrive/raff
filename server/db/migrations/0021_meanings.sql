-- What each file is about, to find it with other words and in other languages. A helper reads the words
-- of every file for that, when there is nothing else to do.
alter table contents add column is_learned boolean not null default false;
create index contents_not_learned on contents (id) where looked = 'done' and not is_learned;
create index contents_not_learned_in on contents (drive_id) where looked = 'done' and not is_learned;
