-- Letters, tables and slides have a small picture of their first page now. They are looked at once
-- more, in the background.
update contents set looked = null where looked = 'done' and file_kind in ('doc', 'sheet');
