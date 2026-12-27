-- What a file is, whatever its name says: pdf, doc, sheet, picture, video, sound, text or zip.
alter table contents add column file_kind text;  -- Empty: unknown, or nobody has looked inside yet

create or replace view items as
  select n.id, n.drive_id, n.parent_id, n.kind, n.name, n.bytes, n.changed_at, c.scan,
    (select p.name from people p where p.id = n.changed_by) as changed_by,
    (select count(*) from access a where a.node_id = n.id and a.level < 40) as shared_with,
    exists (select from links l where l.node_id = n.id
      and (l.expires_at is null or l.expires_at > now()) and is_alive(l)) as has_link,
    n.version_id, coalesce(c.has_small, false) as has_small, coalesce(c.has_large, false) as has_large,
    c.file_kind
  from nodes n
  left join versions v on v.id = n.version_id
  left join contents c on c.id = v.content_id
  where n.trashed_at is null;

-- Everything is looked at once more, in the background. Until then the names decide, as before.
update contents set looked = null where looked is not null;
