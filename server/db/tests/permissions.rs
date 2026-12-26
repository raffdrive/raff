//! The rules that live inside the database: who may do what, and what may never go away.

#![expect(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use raff_db::{Db, testing};
use sqlx::{query, query_scalar};
use uuid::Uuid;

/// Sam's drive with folders inside each other: top > a > b > c.
struct World {
    db: Db,
    sam: Uuid,
    ida: Uuid,
    folders: [Uuid; 4],
}

async fn world() -> World {
    let db = testing::ready().await;
    let [sam, ida] = [person(&db, "sam").await, person(&db, "ida").await];
    let drive = query_scalar("insert into drives (person_id) values ($1) returning id");
    let drive: Uuid = drive.bind(sam).fetch_one(&db).await.unwrap();
    let mut folders = [Uuid::nil(); 4];
    let mut above = None;
    for (folder, name) in folders.iter_mut().zip(["", "a", "b", "c"]) {
        *folder = query_scalar(
            "insert into nodes (drive_id, parent_id, kind, name) values ($1, $2, 'folder', $3)
             returning id",
        )
        .bind(drive)
        .bind(above)
        .bind(name)
        .fetch_one(&db)
        .await
        .unwrap();
        above = Some(*folder);
    }
    let world = World { db, sam, ida, folders };
    world.allow(world.sam, 0, 40).await;
    world
}

async fn person(db: &Db, name: &str) -> Uuid {
    raff_db::people::add(db, name, name, false).await.unwrap().unwrap()
}

impl World {
    async fn run(&self, sql: &'static str, folder: usize) {
        query(sql).bind(self.folders[folder]).execute(&self.db).await.unwrap();
    }

    async fn allow(&self, who: Uuid, folder: usize, level: i16) {
        let allow = query("insert into access (node_id, person_id, level) values ($1, $2, $3)");
        allow.bind(self.folders[folder]).bind(who).bind(level).execute(&self.db).await.unwrap();
    }

    /// What this person may do in each of the four folders.
    async fn levels(&self, who: Uuid) -> [Option<i16>; 4] {
        let mut levels = [None; 4];
        for (level, folder) in levels.iter_mut().zip(self.folders) {
            let ask = query_scalar("select access_of($1, $2)").bind(who).bind(folder);
            *level = ask.fetch_one(&self.db).await.unwrap();
        }
        levels
    }

    async fn kept(&self) -> Vec<bool> {
        query_scalar("select is_kept(id) from unnest($1::uuid[]) id")
            .bind(self.folders)
            .fetch_all(&self.db)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn a_permission_counts_for_everything_below() {
    let world = world().await;
    assert_eq!(world.levels(world.sam).await, [Some(40); 4]);
    assert_eq!(world.levels(world.ida).await, [None; 4]);

    world.allow(world.ida, 2, 10).await;
    assert_eq!(world.levels(world.ida).await, [None, None, Some(10), Some(10)]);
    // The highest one counts, wherever it is.
    world.allow(world.ida, 1, 20).await;
    assert_eq!(world.levels(world.ida).await, [None, Some(20), Some(20), Some(20)]);
}

#[tokio::test]
async fn a_group_gives_its_members_what_it_has() {
    let world = world().await;
    let group = "with g as (insert into groups (name) values ('Family') returning id)
                 insert into access (node_id, group_id, level) select $1, id, 20 from g";
    world.run(group, 1).await;
    assert_eq!(world.levels(world.ida).await, [None; 4]);

    let join = query("insert into group_members select id, $1 from groups").bind(world.ida);
    join.execute(&world.db).await.unwrap();
    assert_eq!(world.levels(world.ida).await, [None, Some(20), Some(20), Some(20)]);

    query("delete from groups").execute(&world.db).await.unwrap();
    assert_eq!(world.levels(world.ida).await, [None; 4]);
}

#[tokio::test]
async fn nobody_opens_what_is_in_the_trash() {
    let world = world().await;
    world.run("update nodes set trashed_at = now() where id = $1", 2).await;
    assert_eq!(world.levels(world.sam).await, [Some(40), Some(40), None, None]);
}

#[tokio::test]
async fn a_damaged_tree_does_not_go_on_for_ever() {
    let world = world().await;
    let [_, a, _, c] = world.folders;
    let circle = query("update nodes set parent_id = $1 where id = $2").bind(c).bind(a);
    circle.execute(&world.db).await.unwrap();
    assert_eq!(world.levels(world.sam).await, [Some(40), None, None, None]);
}

#[tokio::test]
async fn what_is_kept_cannot_be_deleted() {
    let world = world().await;
    world.run("insert into keeps (node_id, reason, created_by) values ($1, 'case 7', $1)", 2).await;
    assert_eq!(world.kept().await, [false, false, true, true]);
    world.run("update nodes set trashed_at = now() where id = $1", 1).await;
    assert_eq!(world.kept().await, [false, false, true, true], "the trash changes nothing");

    world.run("delete from nodes where id = $1", 3).await;
    let delete = query("delete from nodes where id = $1").bind(world.folders[2]);
    delete.execute(&world.db).await.unwrap_err();
}

#[tokio::test]
async fn names_are_sorted_like_people_do_it() {
    let db = testing::ready().await;
    let names: Vec<String> = query_scalar(
        "select n from unnest(array['b', 'Photo 10', 'A', 'photo 9', 'Photo 2', 'ä']) n
         order by n collate by_name",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(names, ["A", "ä", "b", "Photo 2", "photo 9", "Photo 10"]);
}
