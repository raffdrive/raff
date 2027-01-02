//! Normal files and folders become files in Raff.

use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::{Duration, SystemTime};

use raff_api::import::{Done, Import};
use raff_db::{Db, testing};

use crate::browser::disk;
use crate::export::{Folder, export};
use crate::sharing::three;

impl Folder {
    /// Changed so many days after the beginning of 1970.
    pub fn write(&self, path: &str, bytes: &[u8], day: u32) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        let changed_at = SystemTime::UNIX_EPOCH + Duration::from_hours(24) * day;
        File::options().write(true).open(path).unwrap().set_modified(changed_at).unwrap();
    }
}

async fn import(db: &Db, from: &Folder) -> Done {
    let import = Import::new(db.clone(), disk(), &from.0, "IDA@example.com").await.unwrap();
    let mut done = Done::default();
    import.all(&mut done).await.unwrap();
    done
}

/// What is in Ida's drive now, as an export shows it.
async fn files(db: &Db) -> Vec<String> {
    let folder = Folder::new();
    export(db, &folder).await.unwrap();
    let all = folder.all().into_iter();
    all.filter_map(|line| Some(line.strip_prefix("People/ida@example.com/")?.to_owned()))
        .filter(|line| !line.is_empty())
        .collect()
}

#[tokio::test]
async fn a_folder_comes_and_later_only_what_is_new() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    ida.upload(&top, &[("Trip/plan.txt", "from Raff")]).await;

    let from = Folder::new();
    from.write("notes.txt", b"one", 1);
    from.write("Trip/plan.txt", b"older than in Raff", 1);
    from.write("Trip/cafe\u{301}.txt", b"as Apple writes it", 1);
    from.write("Trip/Day 1/empty", b"", 1);
    from.write("film.mp4", &vec![7; 9 * 1024 * 1024], 1);
    fs::create_dir_all(from.0.join("Nothing/in/here")).unwrap();
    let done = import(&db, &from).await;
    assert_eq!(
        done,
        Done { files: 4, newer: vec![from.0.join("Trip/plan.txt")], ..Done::default() }
    );
    let expected = [
        "Nothing/",
        "Nothing/in/",
        "Nothing/in/here/",
        "Trip/",
        "Trip/Day 1/",
        "Trip/Day 1/empty: ",
        "Trip/caf\u{e9}.txt: as Apple writes it",
        "Trip/plan.txt: from Raff",
        "notes.txt: one",
    ];
    let film = |line: &String| line.starts_with("film.mp4: ");
    let now = files(&db).await;
    assert!(now.iter().any(film));
    assert_eq!(now.into_iter().filter(|line| !film(line)).collect::<Vec<_>>(), expected);

    // The old cloud is still used for some days, and then comes the rest.
    from.write("notes.txt", b"two", 2);
    from.write("more.txt", b"new", 2);
    let done = import(&db, &from).await;
    assert_eq!(
        done,
        Done { files: 2, before: 3, newer: vec![from.0.join("Trip/plan.txt")], ..Done::default() }
    );
    let now = files(&db).await;
    assert!(now.contains(&"notes.txt: two".into()) && now.contains(&"more.txt: new".into()));
    let versions = "select count(*) from versions v join nodes n on n.id = v.node_id
        where n.name = 'notes.txt' and v.changed_at in ('1970-01-02Z', '1970-01-03Z')";
    assert_eq!(testing::count(&db, versions).await, 2);
    let done = import(&db, &from).await;
    assert_eq!(
        done,
        Done { before: 5, newer: vec![from.0.join("Trip/plan.txt")], ..Done::default() }
    );
}

#[tokio::test]
async fn opencloud_keeps_its_own_things() {
    let (_, _, _, db, _) = three().await;
    let from = Folder::new();
    for path in [".oc-nodes/3f/a.REV", ".oc-tmp/x", ".Trash/files/old", "a", "b/.Trash/c"] {
        from.write(path, b"", 1);
    }
    assert_eq!(import(&db, &from).await.files, 2);
    assert_eq!(files(&db).await, ["a: ", "b/", "b/.Trash/", "b/.Trash/c: "]);

    // Without OpenCloud these are normal names.
    let from = Folder::new();
    from.write(".Trash/files/old", b"", 1);
    assert_eq!(import(&db, &from).await.files, 1);
}

#[tokio::test]
async fn what_cannot_come_does_not_stop_the_others() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    ida.upload(&top, &[("folder", "is a file here"), ("file/a", "a folder here")]).await;
    let from = Folder::new();
    for path in ["file", "folder/b", "fine", "locked"] {
        from.write(path, b"1", 1);
    }
    fs::set_permissions(from.0.join("locked"), PermissionsExt::from_mode(0o000)).unwrap();
    symlink("/etc/passwd", from.0.join("link")).unwrap();

    let mut done = import(&db, &from).await;
    done.missing.sort();
    let missing = done.missing.iter();
    let missing: Vec<_> =
        missing.map(|line| line.strip_prefix(&*from.0.to_string_lossy()).unwrap()).collect();
    let expected = [
        "/file: There is a folder with this name.",
        "/folder/b: There is a file where its folder should be.",
        "/folder: There is a file where this folder should be.",
        "/link: It is a link, or no file at all.",
        "/locked: Permission denied (os error 13)",
    ];
    assert_eq!((done.files, missing), (1, expected.to_vec()));
}

/// On Linux both can be next to each other, and look the same.
#[tokio::test]
async fn two_ways_to_write_the_same_name() {
    let (_, _, _, db, _) = three().await;
    let from = Folder::new();
    for (path, bytes) in [
        ("caf\u{e9}.txt", "one way"),
        ("cafe\u{301}.txt", "the other way"),
        ("\u{e9}t\u{e9}/a", "a"),
        ("e\u{301}te\u{301}/a", "another a"),
        ("e\u{301}te\u{301}/b", "b"),
    ] {
        from.write(path, bytes.as_bytes(), 1);
    }
    let done = import(&db, &from).await;
    assert_eq!((done.files, done.missing.len()), (3, 2), "{:?}", done.missing);
    let now = files(&db).await;
    let expected = [
        "caf\u{e9}.txt: the other way",
        "\u{e9}t\u{e9}/",
        "\u{e9}t\u{e9}/a: another a",
        "\u{e9}t\u{e9}/b: b",
    ];
    assert_eq!(now, expected);
    // The next time it is the same one that comes, and nothing has two versions.
    let done = import(&db, &from).await;
    assert_eq!((done.files, done.before, done.missing.len()), (0, 3, 2));
}

#[tokio::test]
async fn it_stops_when_the_drive_is_full() {
    let (_, mut ida, _, db, _) = three().await;
    ida.top().await;
    testing::run(&db, "update drives set limit_bytes = 5").await;
    let from = Folder::new();
    from.write("a", b"123456", 1);
    let new = async |email| Import::new(db.clone(), disk(), &from.0, email).await;
    symlink("a", from.0.join("0")).unwrap();
    let mut done = Done::default();
    let full = new("ida@example.com").await.unwrap().all(&mut done).await.unwrap_err();
    assert_eq!(done.missing.len(), 1, "it still says what did not come");
    assert!(full.message.contains("full"), "{full}");
    assert_eq!(new("nobody@example.com").await.err().unwrap(), "nobody can log in with this email");
}
