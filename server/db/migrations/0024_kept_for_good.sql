-- What took hours to find out about the files: what they are about, and what is written in scans and
-- photos. It is small, and so it is in every backup. The search only has a copy.
-- The same bytes in all drives share it. It goes when the last of them is gone.
create table meanings (
  hash  bytea primary key,
  model text  not null, -- who said so. Another model does not understand it
  -- 196 bytes for each piece of the text: where it begins, and 384 numbers. They do not get smaller.
  about bytea storage external not null
);

create table writings (
  hash bytea primary key,
  text text not null -- empty: somebody looked, and there is nothing
);

-- What was found out before is only in the search. Once more, then.
update settings set value = '""' where name = 'meanings';
update contents set looked = null
where looked = 'done' and file_kind in ('picture', 'pdf') and not may_have_writing;
