-- LibreOffice and RTF have a picture of their first page too, and the search no longer finds the signs
-- between the words of an RTF. What was looked at before is looked at once more, in the background.
update contents c set looked = null
where looked = 'done' and (
  file_kind in ('doc', 'sheet') and not has_small
  or file_kind = 'text' and exists (
    select from versions v join nodes n on n.version_id = v.id
    where v.content_id = c.id and n.name ~* '\.(rtf|doc)$'
  )
);
