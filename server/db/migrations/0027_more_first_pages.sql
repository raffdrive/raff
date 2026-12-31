-- Files of the old Office and of LibreOffice have a small picture of their first page too. What has
-- none is looked at once more, in the background.
update contents set looked = null
where looked = 'done' and file_kind in ('doc', 'sheet') and not has_small;
