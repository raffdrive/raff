-- The biggest files of a drive, and how much is in every folder.
create index nodes_big on nodes (drive_id, bytes desc, id)
  where kind = 'file' and trashed_at is null;
create index nodes_folders on nodes (drive_id) where kind = 'folder';
