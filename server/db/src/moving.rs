//! Moves and copies things, with everything in them. Their bytes stay where they are on the disk.

use std::collections::{BTreeMap, HashMap};

use sqlx::{Error, PgConnection, Result, query, query_scalar};
use uuid::Uuid;

use crate::cleaning::{forget_contents, forget_stored, hold as hold_contents};
use crate::files::Node;
use crate::saving::use_space;

#[derive(Debug, PartialEq, Eq)]
pub enum Moved {
    Yes,
    /// Something in it must never be deleted, so it has to stay.
    IsKept,
}

/// Needs [`crate::drives::lock`] for both drives. The parent of this file or folder is in the other
/// drive already.
pub async fn to_drive(db: &mut PgConnection, id: Uuid, from: Uuid, to: Uuid) -> Result<Moved> {
    let all = query_scalar!(
        r#"with recursive down as (
             select $1::uuid as id, 0 as level
             union all
             select n.id, level + 1 from down join nodes n on n.parent_id = down.id
             where n.trashed_at is null and level < 101
           )
           select id as "id!" from down"#,
        id
    );
    let all = all.fetch_all(&mut *db).await?;
    let is_kept = query_scalar!(
        r#"select exists (select from keeps where node_id = any($1)) as "is!""#,
        &all
    );
    if is_kept.fetch_one(&mut *db).await? {
        return Ok(Moved::IsKept);
    }
    // What was deleted before is not for the people of the other drive. It stays in the trash here.
    query!(
        "update nodes n set parent_id = top.id from nodes top
         where n.parent_id = any($1) and n.trashed_at is not null
           and top.drive_id = $2 and top.parent_id is null",
        &all,
        from
    )
    .execute(&mut *db)
    .await?;
    query!("update nodes set drive_id = $2 where id = any($1)", &all, to).execute(&mut *db).await?;
    query!("update uploads set drive_id = $2 where folder_id = any($1)", &all, to)
        .execute(&mut *db)
        .await?;
    move_contents(db, &all, from, to).await?;
    Ok(Moved::Yes)
}

/// Every drive has its own list of bytes. Two of them can say the same place on the disk.
async fn move_contents(db: &mut PgConnection, files: &[Uuid], from: Uuid, to: Uuid) -> Result<()> {
    // First the versions, then their bytes, like the cleaning. Otherwise two wait for each other.
    query!("select from versions where node_id = any($1) for update", files)
        .execute(&mut *db)
        .await?;
    let old = query!(
        "select distinct c.id, c.hash from versions v join contents c on c.id = v.content_id
         where v.node_id = any($1)",
        files
    );
    let old = old.fetch_all(&mut *db).await?;
    let (old, hashes): (Vec<_>, Vec<_>) = old.into_iter().map(|old| (old.id, old.hash)).unzip();
    let lost_by = add_to_drive(&mut *db, &old, &hashes, from, to).await?;
    query!(
        "update versions v set content_id = new.id
         from contents old join contents new on new.drive_id = $3 and new.hash = old.hash
         where v.content_id = old.id and old.id = any($1) and v.node_id = any($2)",
        &old,
        files,
        to
    )
    .execute(&mut *db)
    .await?;
    forget_contents(&mut *db, old).await?;
    forget_stored(db, &lost_by).await
}

/// Says that the other drive has these bytes too. Gives back the files on the disk that lost some of
/// them, see [`forget_stored`].
async fn add_to_drive(
    db: &mut PgConnection,
    old: &[i64],
    hashes: &[Vec<u8>],
    from: Uuid,
    to: Uuid,
) -> Result<Vec<i64>> {
    // Until this transaction ends, nobody deletes or moves any of them, in both drives.
    query!(
        "select from contents where drive_id in ($1, $2) and hash = any($3)
         order by drive_id, hash for update",
        from,
        to,
        hashes
    )
    .execute(&mut *db)
    .await?;
    // If the other drive has the same bytes already, those stay. Only not if the disk lost them.
    let new = query!(
        r#"insert into contents as c
             (drive_id, hash, bytes, stored_file_id, position, is_damaged, scan, scanned_at,
              has_small, has_large, file_kind)
           select $2, hash, bytes, stored_file_id, position, is_damaged, scan, scanned_at,
             has_small, has_large, file_kind
           from contents where id = any($1)
           on conflict (drive_id, hash) do update set is_damaged = false,
             stored_file_id = excluded.stored_file_id, position = excluded.position
             where c.is_damaged and not excluded.is_damaged
           returning c.bytes, old.stored_file_id as "lost_by?""#,
        old,
        to
    );
    let new = new.fetch_all(&mut *db).await?;
    let bytes = new.iter().filter(|new| new.lost_by.is_none()).map(|new| new.bytes).sum();
    use_space(&mut *db, to, bytes).await?;
    Ok(new.iter().filter_map(|new| new.lost_by).collect())
}

/// A copy needs no space, so nothing else would stop somebody from filling the database with them.
const MOST_COPIED: i64 = 200_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Copied {
    As(Uuid),
    /// Somebody else was faster. Nothing of this transaction may stay.
    NameIsTaken,
    TooMany,
}

/// Copies a file or folder into this folder, with everything in it that is not in the trash. Only
/// the newest versions, and without its stars, links and whoever else may open it. Inside of a drive
/// it needs no more space.
///
/// Both drives must be held, see [`crate::drives::try_hold`].
pub async fn copy(
    db: &mut PgConnection,
    person: Uuid,
    item: &Node,
    folder: &Node,
    name: &str,
) -> Result<Copied> {
    let all = query!(
        r#"with recursive down as (
             select $1::uuid as id, null::uuid as parent, 0 as level
             union all
             select n.id, down.id, level + 1 from down join nodes n on n.parent_id = down.id
             where n.trashed_at is null and level < 101
           )
           select down.id as "id!", down.parent, v.id as "version?", c.id as "content?", c.hash as "hash?"
           from down join nodes n on n.id = down.id
           left join versions v on v.id = n.version_id
           left join contents c on c.id = v.content_id
           order by level
           limit $2"#,
        item.id,
        MOST_COPIED + 1
    );
    let all = all.fetch_all(&mut *db).await?;
    if all.len() as i64 > MOST_COPIED {
        return Ok(Copied::TooMany);
    }
    let ids: Vec<_> = all.iter().map(|old| old.id).collect();
    let new_ids: Vec<_> = ids.iter().map(|_| Uuid::now_v7()).collect();
    let new: HashMap<_, _> = ids.iter().zip(&new_ids).collect();
    let new_of = |old: Uuid| new.get(&old).map(|id| **id);
    let parents = all.iter().map(|old| old.parent.and_then(new_of).unwrap_or(folder.id));
    let parents: Vec<_> = parents.collect();
    let versions: Vec<_> = all.iter().map(|old| old.version).collect();
    let new_versions: Vec<_> = all.iter().map(|old| old.version.map(|_| Uuid::now_v7())).collect();
    let contents = all.into_iter().filter_map(|old| old.content.zip(old.hash));
    let (contents, hashes): (Vec<_>, Vec<_>) =
        contents.collect::<BTreeMap<_, _>>().into_iter().unzip();
    if folder.drive == item.drive {
        hold_contents(&mut *db, &contents).await?;
    } else {
        let lost_by = add_to_drive(&mut *db, &contents, &hashes, item.drive, folder.drive).await?;
        forget_stored(&mut *db, &lost_by).await?;
    }
    let done = query!(
        "insert into nodes
           (id, drive_id, parent_id, kind, name, bytes, version_id, changed_at, changed_by)
         select new.id, $1, new.parent, n.kind, case when n.id = $2 then $3 else n.name end,
           coalesce(c.bytes, 0), new.version, coalesce(v.changed_at, now()), $4
         from unnest($5::uuid[], $6::uuid[], $7::uuid[], $8::uuid[], $9::uuid[])
           new (old, id, parent, old_version, version)
         join nodes n on n.id = new.old
         left join versions v on v.id = new.old_version
         left join contents c on c.id = v.content_id
         on conflict (parent_id, name) where trashed_at is null do nothing",
        folder.drive,
        item.id,
        name,
        person,
        &ids,
        &new_ids,
        &parents,
        &versions as _,
        &new_versions as _
    );
    match done.execute(&mut *db).await {
        Ok(done) if done.rows_affected() == ids.len() as u64 => {}
        // Without the folder, what is in it has no place.
        Err(Error::Database(error)) if !error.is_foreign_key_violation() => {
            return Err(Error::Database(error));
        }
        Ok(_) | Err(Error::Database(_)) => return Ok(Copied::NameIsTaken),
        Err(error) => return Err(error),
    }
    // Whoever saved a file may open it before the virus scanner has seen it. Copying what somebody
    // else saved must not be a way around that.
    let done = query!(
        "insert into versions (id, node_id, content_id, changed_at, created_by)
         select new.id, new.node, mine.id, v.changed_at,
           case when c.scan = 'clean' then $2 else v.created_by end
         from unnest($3::uuid[], $4::uuid[], $5::uuid[]) new (old, id, node)
         join versions v on v.id = new.old
         join contents c on c.id = v.content_id
         join contents mine on mine.drive_id = $1 and mine.hash = c.hash",
        folder.drive,
        person,
        &versions as _,
        &new_versions as _,
        &new_ids
    );
    // Somebody saved a newer one meanwhile, and the old one is gone already. Better nothing than an
    // empty file.
    let files = versions.iter().flatten().count();
    if done.execute(db).await?.rows_affected() != files as u64 {
        return Err(Error::RowNotFound);
    }
    new_of(item.id).map(Copied::As).ok_or(Error::RowNotFound)
}
