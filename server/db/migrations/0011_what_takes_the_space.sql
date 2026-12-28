-- The biggest files of a drive, and how much is in every folder.
create index nodes_big on nodes (drive_id, bytes desc, id)
  where kind = 'file' and trashed_at is null;
create index nodes_folders on nodes (drive_id) where kind = 'folder';

-- Files with an older version, now or before. Without this, looking for those of one drive would read
-- the older versions of all drives.
alter table nodes add column has_old boolean not null default false;
update nodes set has_old = true
  where id in (select node_id from versions where replaced_at is not null);
create index nodes_with_old on nodes (drive_id) where has_old;
