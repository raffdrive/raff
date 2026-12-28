-- What happened in a folder, and how often somebody opened a link.

alter table actions add column folder_id uuid;      -- of a file or folder: where it was right after it

-- For what happened before this, the folder of today is close enough. A file that was saved in the
-- same moment in which it began to exist was new.
update actions a set folder_id = n.parent_id,
    action = case when a.action = 'file_saved' and a.at = n.created_at then 'file_added' else a.action end
  from nodes n where n.id = a.node_id;

create index actions_folder on actions (folder_id, at desc) where folder_id is not null;
create index actions_left on actions ((detail ->> 'from'), at desc) where action = 'moved';

alter table links add column opened bigint not null default 0;
alter table links add column last_opened_at timestamptz;
