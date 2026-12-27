//! Everything as normal files and folders.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use raff_api::export::{Done, Export};
use raff_db::{Db, testing};

use crate::browser::disk;
use crate::sharing::three;

/// An empty folder that is gone afterwards.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        let name = raff_core::key::new().unwrap();
        Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join("exports").join(name))
    }

    /// Everything in it: the path, and what is in the file.
    pub fn all(&self) -> Vec<String> {
        let (mut folders, mut all) = (vec![self.0.clone()], Vec::new());
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(&self.0).unwrap().display().to_string();
                if path.is_dir() {
                    all.push(name + "/");
                    folders.push(path);
                } else {
                    all.push(format!("{name}: {}", fs::read_to_string(path).unwrap()));
                }
            }
        }
        all.sort();
        all
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub async fn export(db: &Db, to: &Folder) -> Result<Done, String> {
    Export { db: db.clone(), disk: disk() }.all(&to.0).await
}

#[tokio::test]
async fn everything_as_normal_files() {
    let (mut sam, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    ida.upload(&top, &[("notes.txt", "old"), ("Trip/Day 1/boat.jpg", "a boat")]).await;
    ida.upload(&top, &[("notes.txt", "new"), ("gone", "in the trash")]).await;
    ida.add_folder(&top, "Empty").await;
    let (_, items) = ida.get(&format!("/api/folders/{top}")).await;
    let gone = items["items"].as_array().unwrap().iter().find(|item| item["name"] == "gone");
    ida.delete(gone.unwrap()["id"].as_str().unwrap()).await;
    let (_, first) = sam.add_drive("A/B", None).await;
    let (_, second) = sam.add_drive("A-B", None).await;
    let who = testing::id_of(&db, "ida").await.to_string();
    for (folder, text) in [(&first, "one"), (&second, "two")] {
        sam.give(folder, "person", &who, "edit").await;
        ida.upload(folder, &[("here", text)]).await;
    }
    testing::run(&db, "update nodes set changed_at = to_timestamp(86400) where name = 'here'")
        .await;

    let folder = Folder::new();
    assert_eq!(export(&db, &folder).await, Ok(Done { files: 4, missing: 0 }));
    let expected = [
        "People/",
        "People/ida@example.com/",
        "People/ida@example.com/Empty/",
        "People/ida@example.com/Trip/",
        "People/ida@example.com/Trip/Day 1/",
        "People/ida@example.com/Trip/Day 1/boat.jpg: a boat",
        "People/ida@example.com/notes.txt: new",
        "Shared/",
        "Shared/A-B (2)/",
        "Shared/A-B (2)/here: two",
        "Shared/A-B/",
        "Shared/A-B/here: one",
    ];
    assert_eq!(folder.all(), expected);
    let here = fs::metadata(folder.0.join("Shared/A-B/here")).unwrap();
    assert_eq!(here.modified().unwrap(), SystemTime::UNIX_EPOCH + Duration::from_hours(24));

    let again = export(&db, &folder).await.unwrap_err();
    assert!(again.contains("has something in it already"), "{again}");
}

#[tokio::test]
async fn one_bad_file_does_not_stop_the_others() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    for name in ["a", "changed", "missing", "virus", "z"] {
        ida.upload(&top, &[(name, name)]).await;
    }
    for problem in [
        "update contents set hash = sha256('other') where bytes = length('changed')
           and id in (select content_id from versions where node_id in
             (select id from nodes where name = 'changed'))",
        "update stored_files set path = 'nowhere' where id in (select stored_file_id from contents
           where hash = sha256('missing'))",
        "update contents set scan = 'infected' where hash = sha256('virus')",
    ] {
        testing::run(&db, problem).await;
    }
    let folder = Folder::new();
    assert_eq!(export(&db, &folder).await, Ok(Done { files: 2, missing: 3 }));
    // Better a damaged file than none.
    let ida = "People/ida@example.com/";
    let files = ["a: a", "changed: changed", "z: z"].map(|file| format!("{ida}{file}"));
    assert_eq!(folder.all()[2..], files);
}
