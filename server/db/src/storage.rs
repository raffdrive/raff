//! What takes the space in a drive.

use std::cmp::Reverse;
use std::collections::HashMap;

use sqlx::{PgConnection, Result, query, query_scalar};
use uuid::Uuid;

/// The bytes that are used, once for every content: the same file twice needs no more space.
#[derive(Debug)]
pub struct Parts {
    pub used: i64,
    /// Only older versions of files need these.
    pub versions: i64,
    /// Only the trash needs these.
    pub trash: i64,
}

pub async fn parts(db: &mut PgConnection, drive: Uuid) -> Result<Parts> {
    // First whatever the trash or an older version needs, then who else needs the same. "offset 0"
    // keeps Postgres looking these up one by one: there are few of them, even in a huge drive.
    let parts = query!(
        r#"with recursive dead as (
             select id from nodes where drive_id = $1 and trashed_at is not null
             union
             select n.id from dead join nodes n on n.parent_id = dead.id
           ), maybe as (
             select v.content_id from dead cross join lateral
               (select content_id from versions where node_id = dead.id offset 0) v
             union
             select v.content_id from nodes n cross join lateral
               (select content_id from versions
                where node_id = n.id and replaced_at is not null offset 0) v
             where n.drive_id = $1 and n.has_old
           ), once as (
             select maybe.content_id, bool_and(dead.id is not null) as is_dead
             from maybe
             cross join lateral (select node_id, replaced_at from versions v
               where v.content_id = maybe.content_id offset 0) v
             left join dead on dead.id = v.node_id
             group by maybe.content_id
             having not bool_or(dead.id is null and v.replaced_at is null)
           )
           select (select coalesce(sum(bytes), 0)::bigint from drive_usage where drive_id = $1) as "used!",
             coalesce(sum(bytes) filter (where not is_dead), 0)::bigint as "versions!",
             coalesce(sum(bytes) filter (where is_dead), 0)::bigint as "trash!"
           from once cross join lateral
             (select bytes from contents c where c.id = once.content_id offset 0) c"#,
        drive
    );
    let parts = parts.fetch_one(db).await?;
    Ok(Parts { used: parts.used, versions: parts.versions, trash: parts.trash })
}

/// The biggest files first. Not those in a folder that is in the trash: nobody may open them there.
pub async fn files(
    db: &mut PgConnection,
    person: Uuid,
    drive: Uuid,
    most: i64,
) -> Result<Vec<Uuid>> {
    // "offset 0": one after the other from the index, until there are enough.
    query_scalar!(
        "select id from (
           select id from nodes where drive_id = $1 and kind = 'file' and trashed_at is null
           order by bytes desc, id offset 0
         ) big
         where access_of($2, id) is not null limit $3",
        drive,
        person,
        most
    )
    .fetch_all(db)
    .await
}

struct Folder {
    id: Uuid,
    /// Nothing for the top folder.
    parent: Option<Uuid>,
    is_trashed: bool,
    bytes: i64,
}

/// The folders with the most in them, also in the folders below. One that only has a big folder in
/// it says nothing new, so it is left out.
pub async fn folders(db: &mut PgConnection, drive: Uuid, most: usize) -> Result<Vec<(Uuid, i64)>> {
    // Postgres adds up the files. From folder to folder, this is much faster.
    let folders = query!(
        r#"select f.id, f.parent_id, f.trashed_at is not null as "is_trashed!",
             coalesce(files.bytes, 0)::bigint as "bytes!"
           from nodes f
           left join (select parent_id, sum(bytes) as bytes from nodes
             where drive_id = $1 and kind = 'file' and trashed_at is null group by parent_id) files
             on files.parent_id = f.id
           where f.drive_id = $1 and f.kind = 'folder'"#,
        drive
    );
    let folders = folders.fetch_all(db).await?.into_iter().map(|it| Folder {
        id: it.id,
        parent: it.parent_id,
        is_trashed: it.is_trashed,
        bytes: it.bytes,
    });
    Ok(biggest(folders.collect(), most))
}

fn biggest(folders: Vec<Folder>, most: usize) -> Vec<(Uuid, i64)> {
    let mut below = HashMap::<_, Vec<_>>::new();
    for folder in folders.iter().filter(|folder| !folder.is_trashed) {
        below.entry(folder.parent).or_default().push(folder);
    }
    // First every folder before those in it. The other way around, all that is below is ready.
    let mut order = below.get(&None).cloned().unwrap_or_default();
    let mut at = 0;
    while let Some(folder) = order.get(at) {
        order.extend(below.get(&Some(folder.id)).into_iter().flatten());
        at += 1;
    }
    let mut all = HashMap::new(); // how much is in a folder, and in the biggest one in it
    for folder in order.iter().rev() {
        let (bytes, biggest) = all.get(&folder.id).copied().unwrap_or_default();
        let bytes = bytes + folder.bytes;
        all.insert(folder.id, (bytes, biggest));
        if let Some(parent) = folder.parent {
            let (sum, biggest) = all.entry(parent).or_insert((0, 0));
            *sum += bytes;
            *biggest = bytes.max(*biggest);
        }
    }
    let named = order.iter().filter(|folder| folder.parent.is_some());
    let sizes = named.filter_map(|folder| Some((folder.id, *all.get(&folder.id)?)));
    let says_more = sizes.filter(|(_, (bytes, biggest))| biggest * 10 < bytes * 9);
    let mut found: Vec<_> = says_more.map(|(id, (bytes, _))| (id, bytes)).collect();
    found.sort_unstable_by_key(|&(id, bytes)| (Reverse(bytes), id));
    found.truncate(most);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_with_only_a_big_folder_in_it_is_left_out() {
        let id = Uuid::from_u128;
        let folder = |n, parent: u128, bytes| Folder {
            id: id(n),
            parent: (parent > 0).then(|| id(parent)),
            is_trashed: n == 7,
            bytes,
        };
        // 1 is the top. 2 has nearly nothing but 3, and 5 is empty. 7 is in the trash, with 8 in it.
        let folders = vec![
            folder(8, 7, 500),
            folder(3, 2, 100),
            folder(2, 1, 1),
            folder(4, 3, 60),
            folder(1, 0, 9),
            folder(5, 1, 0),
            folder(6, 1, 20),
            folder(7, 1, 500),
        ];
        assert_eq!(biggest(folders, 10), [(id(3), 160), (id(4), 60), (id(6), 20)]);
    }
}
