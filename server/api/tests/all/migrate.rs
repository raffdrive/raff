//! Whole clouds move, with everybody in them.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

use axkit::axum::Router;
use axkit::prelude::StatusCode;
use raff_api::migrate::{Cloud, Migration, Part, Report, Wishes, nextcloud, opencloud};
use raff_core::vault::Vault;
use raff_db::{Db, testing};
use serde_bytes::ByteBuf;
use serde_json::{Value, json};

use crate::browser::{Browser, disk, owner, raff};
use crate::export::Folder;

/// The first second of day `number` after the beginning of 1970.
fn day(number: i64) -> i64 {
    number * 24 * 60 * 60
}

async fn migrate(db: &Db, cloud: Cloud, wishes: Wishes) -> Report {
    let vault = Vault::open(env!("CARGO_TARGET_TMPDIR").as_ref()).unwrap();
    let mut report = Report::default();
    let migration = Migration { db: db.clone(), disk: disk(), vault, cloud, wishes };
    migration.run(&mut report).await.unwrap();
    report
}

fn all() -> Wishes {
    Wishes { with: vec![Part::All], ..Wishes::default() }
}

/// Who may do what: "Trip: Omar 20".
async fn access(db: &Db) -> Vec<String> {
    let sql = "select coalesce(nullif(n.name, ''), d.name) || ': ' || coalesce(p.name, g.name) || ' ' || a.level
        from access a join nodes n on n.id = a.node_id join drives d on d.id = n.drive_id
        left join people p on p.id = a.person_id left join groups g on g.id = a.group_id
        where a.level < 40";
    let mut all = testing::texts(db, sql).await;
    all.sort();
    all
}

async fn versions(db: &Db) -> Vec<String> {
    let sql = "select n.name || ' of ' || to_char(v.changed_at at time zone 'utc', 'YYYY-MM-DD')
          || case when v.id = n.version_id then ', now' when n.has_old then ', old' else '?' end
        from versions v join nodes n on n.id = v.node_id where n.has_old order by v.changed_at, 1";
    testing::texts(db, sql).await
}

async fn open(raff: &Router, key: &str, password: Option<&str>) -> (StatusCode, Value) {
    let open = json!({ "key": key, "password": password });
    Browser::new(raff).send("POST", "/api/links/open", open).await
}

fn nextcloud_files() -> Folder {
    let data = Folder::new();
    data.write("ida/files/Trip/plan.txt", b"plan 3", 3);
    data.write("ida/files_versions/Trip/plan.txt.v86400", b"plan 1", 1);
    data.write("ida/files_versions/Trip/plan.txt.v172800", b"plan 2", 2);
    data.write("ida/files/budget.txt", b"money", 1);
    data.write("omar/files/Music/a.txt", b"la", 1);
    data.write("__groupfolders/1/files/one.txt", b"song 2", 3);
    data.write("__groupfolders/1/versions/7/172800", b"song 1", 2);
    data
}

fn shared(kind: u32, with: Option<&str>, at: &str, permissions: u32) -> Value {
    json!({
        "type": kind, "with": with, "at": at, "name": at, "owner": "ida", "is_dead": false, "permissions": permissions,
        "until": null, "no_download": false, "token": null, "password": null,
    })
}

fn nextcloud_known() -> Value {
    let mut link = shared(3, None, "ida/files/Trip", 17);
    link["token"] = "oldtoken1".into();
    // "boat", as the `password_hash` of PHP writes it.
    link["password"] = "1|$2y$04$z9lHEU0cIomYHtJ9ckZFXe0UcgEqutYBCBbVmpgr3DDZkogRb8ale".into();
    link["until"] = day(50_000).into();
    let person = |id: &str, home| json!({ "id": id, "name": id, "email": format!("{id}@example.com"), "is_off": false, "is_guest": false, "home": home, "is_elsewhere": false });
    json!({
        "people": [person("ida", Some("ida")), person("omar", Some("omar")), person("zoe", None)],
        "groups": [{ "id": "family", "name": "Family", "people": ["ida", "omar"] }],
        "drives": [{ "name": "Choir", "folder": "__groupfolders/1/files", "members": [
            { "type": "group", "id": "family", "permissions": 31, "manages": false },
        ] }],
        "shares": [shared(0, Some("omar"), "ida/files/Trip", 31), shared(1, Some("family"), "ida/files/budget.txt", 1), link],
        "stars": [{ "person": "omar", "at": "ida/files/Trip" }],
        "tags": [{ "name": "summer", "at": "ida/files/budget.txt" }],
        "rules": [], "locked": [], "strangers": [], "external": [], "are_links_off": false,
        "versions": [{ "of": "__groupfolders/1/files/one.txt", "file": "__groupfolders/1/versions/7/172800", "changed_at": 172_800 }],
    })
}

fn nextcloud(data: &Folder, known: &Value) -> Cloud {
    nextcloud::read(&data.0, &known.to_string()).unwrap()
}

#[tokio::test]
async fn a_whole_nextcloud_moves() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    let (data, known) = (nextcloud_files(), nextcloud_known());

    // First only a look: it says the same, and nothing is there afterwards.
    let look = migrate(&db, nextcloud(&data, &known), Wishes { dry_run: true, ..all() }).await;
    assert_eq!(
        look.spaces,
        [
            "ida, now ida@example.com: 2 new, 11 B",
            "omar, now omar@example.com: 1 new, 2 B",
            "Choir: 1 new, 6 B"
        ]
    );
    assert_eq!(testing::count(&db, "select count(*) from people").await, 1);
    assert_eq!(testing::count(&db, "select count(*) from drives where person_id is null").await, 0);

    let done = migrate(&db, nextcloud(&data, &known), all()).await;
    let came = BTreeMap::from([
        (Part::Accounts, 3),
        (Part::Groups, 1),
        (Part::SharedDrives, 1),
        (Part::Shares, 2),
        (Part::Links, 1),
        (Part::Versions, 3),
        (Part::Starred, 1),
        (Part::Tags, 1),
    ]);
    assert_eq!((done.came, look.came), (came.clone(), came));
    assert_eq!((done.files.files, done.files.missing.len()), (4, 0), "{:?}", done.files);
    assert_eq!(done.behind, ["Choir: nobody here manages it, so Sam does now"]);
    assert!(done.invited.iter().all(|(_, link)| link.contains("/invited#")), "{:?}", done.invited);

    let expected = ["Choir: Family 20", "Choir: Sam 30", "Trip: omar 20", "budget.txt: Family 10"];
    assert_eq!(access(&db).await, expected);
    let expected = [
        "plan.txt of 1970-01-02, old",
        "one.txt of 1970-01-03, old",
        "plan.txt of 1970-01-03, old",
        "one.txt of 1970-01-04, now",
        "plan.txt of 1970-01-04, now",
    ];
    assert_eq!(versions(&db).await, expected);
    // The old link, with its old password.
    assert_eq!(open(&raff, "oldtoken1", None).await.1["needsPassword"], true);
    assert_eq!(open(&raff, "oldtoken1", Some("coat")).await.0, StatusCode::FORBIDDEN);
    assert_eq!(open(&raff, "oldtoken1", Some("boat")).await.1["item"]["name"], "Trip");
    assert!(testing::mistakes(&db).await.is_empty());

    // Nothing comes twice.
    let again = migrate(&db, nextcloud(&data, &known), all()).await;
    assert_eq!((again.came, again.files.files, again.files.before), (BTreeMap::new(), 0, 4));
}

/// The newest version of the first time is an old one the second time. Nextcloud then forgets the
/// part of a second, so it must be recognized by what is in it.
#[tokio::test]
async fn people_go_on_working_in_the_old_cloud() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    let (data, known) = (nextcloud_files(), nextcloud_known());
    let plan = data.0.join("ida/files/Trip/plan.txt");
    let at = SystemTime::UNIX_EPOCH + Duration::from_millis(3 * 24 * 60 * 60 * 1000 + 250);
    File::options().write(true).open(&plan).unwrap().set_modified(at).unwrap();
    migrate(&db, nextcloud(&data, &known), all()).await;

    fs::rename(plan, data.0.join("ida/files_versions/Trip/plan.txt.v259200")).unwrap();
    data.write("ida/files/Trip/plan.txt", b"plan 4", 4);
    // As long as the one before, and from the same second.
    data.write("ida/files_versions/Trip/plan.txt.v345600", b"plan X", 4);
    let done = migrate(&db, nextcloud(&data, &known), all()).await;
    assert_eq!((done.files.files, done.files.versions), (1, 1));
    let plans = versions(&db).await.into_iter().filter(|it| it.starts_with("plan"));
    let expected = [
        "plan.txt of 1970-01-02, old",
        "plan.txt of 1970-01-03, old",
        "plan.txt of 1970-01-04, old",
        "plan.txt of 1970-01-05, now",
        "plan.txt of 1970-01-05, old",
    ];
    assert_eq!(plans.collect::<Vec<_>>(), expected);
}

/// Everything besides the files is a choice, and nobody gets in by accident.
#[tokio::test]
async fn only_what_was_asked_for() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    crate::browser::person(&db, "ida").await;
    let (data, known) = (nextcloud_files(), nextcloud_known());
    let done = migrate(&db, nextcloud(&data, &known), Wishes::default()).await;
    assert_eq!(
        (done.spaces.as_slice(), done.came.len()),
        (&["ida, now ida@example.com: 2 new".to_owned()][..], 0)
    );
    let parts: Vec<_> = done.not_asked.iter().map(|(part, count)| (*part, *count)).collect();
    let expected = [
        (Part::Accounts, 2),
        (Part::Groups, 1),
        (Part::SharedDrives, 1),
        (Part::Shares, 2),
        (Part::Links, 1),
        (Part::Versions, 2),
        (Part::Starred, 1),
        (Part::Tags, 1),
    ];
    assert_eq!(parts, expected);
    assert_eq!(
        done.behind,
        ["omar, with all files: nobody in Raff has the email omar@example.com"]
    );
    assert!(access(&db).await.is_empty());

    // Omar has no account, so there is nobody to share with.
    let wishes = Wishes { with: vec![Part::Shares], only: vec!["ida".into()], ..Wishes::default() };
    let done = migrate(&db, nextcloud(&data, &known), wishes).await;
    let expected = [
        "ida: Trip: shared with omar, who has no account in Raff",
        "ida: budget.txt: shared with the group Family, which is not in Raff",
    ];
    assert_eq!(done.behind, expected);

    // Somebody else has this email there, or it is another one here.
    let person = vec![("omar".into(), "sam@example.com".into())];
    let done = migrate(&db, nextcloud(&data, &known), Wishes { person, ..Wishes::default() }).await;
    assert_eq!(
        done.spaces,
        ["ida, now ida@example.com: 0 new", "omar, now sam@example.com: 1 new"]
    );
}

#[tokio::test]
async fn nobody_may_do_more_than_before() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    let (data, mut known) = (nextcloud_files(), nextcloud_known());
    let with = |mut share: Value, name: &str, value: Value| {
        share[name] = value;
        share
    };
    let trip = "ida/files/Trip";
    known["shares"] = json!([
        shared(0, Some("omar"), trip, 1 + 2), // may change, but not add or delete
        shared(0, Some("zoe"), trip, 4),      // may only add
        with(shared(0, Some("zoe"), trip, 1), "until", day(50_000).into()),
        with(shared(0, Some("zoe"), trip, 1), "until", day(1).into()), // over
        with(shared(0, Some("zoe"), trip, 1), "no_download", true.into()),
        shared(7, Some("team"), trip, 31),
        with(shared(3, None, trip, 1), "token", "first".into()),
        with(shared(3, None, trip, 1 + 2 + 4 + 8), "token", "second".into()),
        with(
            with(shared(3, None, "ida/files/budget.txt", 1), "token", "third".into()),
            "password",
            "5baa61e4".into()
        ),
        shared(0, Some("zoe"), "omar/files/Music", 1),
        with(shared(3, None, "omar/files/Music", 1), "token", "fourth".into()),
    ]);
    known["rules"] = json!(["omar/files/Music/a.txt", "__groupfolders/1/files/one.txt"]);
    let done = migrate(&db, nextcloud(&data, &known), all()).await;
    let expected = [
        "Choir: parts of it are closed for some people, and Raff has no such rule. So only who manages it can open it. Please share it yourself",
        "Choir: nobody here manages it, so Sam does now",
        "omar: Music: a folder in it or above it is closed for some people, and Raff has no such rule",
        "omar: Music: a folder in it or above it is closed for some people, and Raff has no such rule",
        "ida: Trip: it has more than one link, and only the newest one came",
        "ida: budget.txt: its link has a password that Raff cannot check. Please make a new link",
        "ida: Trip: others could change a part of it. Now they can only look",
        "ida: Trip: others could add files there without seeing them. Raff has nothing like that",
        "ida: Trip: shared only until some day. In Raff only links have an end",
        "ida: Trip: shared without the right to download. Raff cannot promise that",
        "ida: Trip: shared with a team of Nextcloud. Raff has only groups",
        "ida: Trip: whoever has the link could also change something. Now they can only look and download",
    ];
    let mut behind = done.behind.clone();
    behind.sort();
    let mut expected = expected.to_vec();
    expected.sort_unstable();
    assert_eq!(behind, expected);
    assert_eq!(access(&db).await, ["Choir: Sam 30", "Trip: omar 10"]);
    assert_eq!(open(&raff, "first", None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(open(&raff, "second", None).await.0, StatusCode::OK);
}

/// Two things with one name are two things, and nobody learns more from it than before.
#[tokio::test]
async fn one_name_does_not_open_what_belongs_to_others() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    let (data, mut known) = (nextcloud_files(), nextcloud_known());
    data.write("__groupfolders/2/files/pay.txt", b"much", 1);
    let member = |id: &str, permissions: u32, manages: bool| json!({ "type": "group", "id": id, "permissions": permissions, "manages": manages });
    let drive = |id: u32, name: &str, members: &[Value]| json!({ "name": name, "folder": format!("__groupfolders/{id}/files"), "members": members });
    known["groups"] = json!([
        { "id": "a", "name": "Team", "people": ["ida"] },
        { "id": "b", "name": "team", "people": ["omar"] },
        { "id": "family", "name": "Family", "people": ["ida"] },
    ]);
    known["drives"] = json!([drive(1, "Choir", &[]), drive(2, "Choir", &[])]);
    known["people"][1]["email"] = "ida@example.com".into();
    known["shares"] = json!([
        shared(1, Some("a"), "ida/files/Trip", 1),
        shared(1, Some("family"), "ida/files/budget.txt", 1),
    ]);
    let sam = "insert into group_members select g.id, p.id from groups g, people p";
    testing::run(&db, "insert into groups (name) values ('Family')").await;
    testing::run(&db, sam).await;
    let person = vec![("ida".into(), "ida@example.com".into())];
    let done = migrate(&db, nextcloud(&data, &known), Wishes { person, ..all() }).await;
    let twice = "another group there has the same name. Give one of them another name first";
    let drives = "Choir: another one there has the same name, so none of them came. Give one of them another name first";
    let expected = [
        "omar, with all files: somebody else there has the email ida@example.com too. Say who is who with --person omar=<email>".into(),
        format!("The group Team: {twice}"),
        format!("The group team: {twice}"),
        "The group Family: it is in Raff already, and there Sam can open what is shared with it too".into(),
        "The group Family: it is in Raff already. ida can now open what is shared with it there".into(),
        drives.into(),
        drives.into(),
        "ida: Trip: shared with the group Team, which is not in Raff".into(),
    ];
    assert_eq!(done.behind, expected);
    assert_eq!(access(&db).await, ["budget.txt: Family 10"]);

    // Whoever may only look does not manage it, whatever else Nextcloud lets them do.
    known["drives"] =
        json!([drive(1, "Choir", &[member("family", 1, false), member("family", 31, true)])]);
    let only = vec!["Choir".into()];
    migrate(&db, nextcloud(&data, &known), Wishes { only, ..all() }).await;
    assert_eq!(access(&db).await, ["Choir: Family 10", "Choir: Sam 30", "budget.txt: Family 10"]);
}

/// Who cannot open something there any more does not get it back by moving.
#[tokio::test]
async fn what_is_over_there_stays_over() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    crate::browser::person(&db, "omar").await;
    let (data, mut known) = (nextcloud_files(), nextcloud_known());
    let with = |mut share: Value, changes: Value| {
        share.as_object_mut().unwrap().extend(changes.as_object().unwrap().clone());
        share
    };
    let song = "__groupfolders/1/files/one.txt";
    known["people"][1]["is_off"] = true.into();
    known["people"][2]["is_guest"] = true.into();
    known["groups"][0]["people"] = json!(["ida", "omar", "zoe"]);
    known["strangers"] = json!(["mia"]);
    known["drives"][0]["members"][0]["permissions"] = (1 + 2).into();
    known["shares"] = json!([
        shared(0, Some("omar"), "ida/files/Trip", 1),
        with(shared(3, None, "ida/files/Trip", 1), json!({ "token": "dead", "is_dead": true })),
        // Zora is not in the group any more. Ida is, but nobody in it may share.
        shared(0, Some("ida"), song, 1),
        with(shared(0, Some("zoe"), song, 1), json!({ "owner": "zora" })),
        with(shared(3, None, song, 1), json!({ "token": "off" })),
        with(shared(3, None, "ida/files/Trip/plan.txt", 1), json!({ "token": "closed" })),
    ]);
    known["rules"] = json!(["ida/files/Trip"]);
    let done = migrate(&db, nextcloud(&data, &known), all()).await;
    let dead =
        "it does not open in the old cloud any more, or whoever shared it is switched off there";
    let closed = "a folder in it or above it is closed for some people, and Raff has no such rule";
    let expected = [
        "omar, with all files: switched off there. So only their own files come, and nothing that others shared with them. What came before stays open, so perhaps switch them off in Raff too".into(),
        "zoe: a guest there. Raff has no guests: with an account they could store and share files of their own. Make one if you want that, or send a link".into(),
        "The group Family: 2 of its people do not come into it, because they have no account in Raff or are switched off".into(),
        "Choir: nobody here manages it, so Sam does now".into(),
        format!("ida: Trip: {closed}"),
        format!("Choir: one.txt: {dead}"),
        format!("ida: Trip/plan.txt: {closed}"),
        format!("Choir: one.txt: {dead}"),
        format!("ida: Trip: {dead}"),
        "mia, with all files: Nextcloud does not know this person. If people come from LDAP: does it answer?".into(),
        "Choir: others could change a part of it. Now they can only look".into(),
    ];
    assert_eq!(done.behind, expected);
    assert_eq!(done.spaces[1], "omar, now omar@example.com: 1 new");
    assert_eq!(access(&db).await, ["Choir: Family 10", "Choir: Sam 30", "one.txt: ida 10"]);
    let family = "select p.name from group_members m join people p on p.id = m.person_id";
    assert_eq!(testing::texts(&db, family).await, ["ida"]);
}

/// Between two runs people already work in Raff.
#[tokio::test]
async fn what_somebody_did_in_raff_meanwhile_counts() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    let (data, mut known) = (nextcloud_files(), nextcloud_known());
    migrate(&db, nextcloud(&data, &known), all()).await;
    // A dry run now says that there is nothing to do, and a real one does nothing.
    let look = migrate(&db, nextcloud(&data, &known), Wishes { dry_run: true, ..all() }).await;
    assert_eq!((look.came, look.files.before), (BTreeMap::new(), 4));

    // The last run was stopped before it could say the links, and something got stricter there.
    testing::run(
        &db,
        "delete from invitations i using people p where p.id = i.person_id and p.name = 'ida'",
    )
    .await;
    let mut stricter = known.clone();
    stricter["shares"][0]["permissions"] = 1.into();
    stricter["shares"][1]["is_dead"] = true.into();
    stricter["shares"][2]["until"] = day(40_000).into();
    let done = migrate(&db, nextcloud(&data, &stricter), all()).await;
    let expected = [
        "Choir: it is in Raff already, and there Sam can do more in it than before",
        "ida: Trip: omar can do more with it in Raff than there. Change that in Raff if it is wrong",
        "ida: budget.txt: it does not open in the old cloud any more, or whoever shared it is switched off there. But it came before, and is still open in Raff. Close it there if that is wrong",
        "ida: Trip: its link has another password or end date in Raff than there. Change that in Raff if it is wrong",
        "2 people got a link before and have not used it yet. If one is lost, make a new one under Admin, People",
    ];
    assert_eq!(done.behind, expected);
    let invited: Vec<_> = done.invited.iter().map(|(email, _)| email.as_str()).collect();
    assert_eq!(invited, ["ida@example.com"]);

    testing::run(&db, "update nodes set name = 'Journey' where name = 'Trip'").await;
    testing::run(&db, "update people set disabled_at = now() where name = 'omar'").await;
    known["rules"] = json!(["__groupfolders/1/files/one.txt"]);
    let done = migrate(&db, nextcloud(&data, &known), all()).await;
    let expected = [
        "omar, with all files: switched off in Raff",
        "The group Family: 1 of its people do not come into it, because they have no account in Raff or are switched off",
        "Choir: parts of it are closed for some people, and Raff has no such rule. So only who manages it can open it. Please share it yourself",
        "Choir: it is in Raff already, and there Sam, Family can do more in it than before",
        "ida: Trip: shared with omar, who has no account in Raff",
        "ida: Trip: somebody moved or deleted it in Raff, and its link stays there",
        "2 people got a link before and have not used it yet. If one is lost, make a new one under Admin, People",
    ];
    assert_eq!(done.behind, expected);
    assert!(done.invited.is_empty());
    assert_eq!(open(&raff, "oldtoken1", Some("boat")).await.1["item"]["name"], "Journey");
}

/// What OpenCloud writes onto a file.
fn write_on(file: &Path, attributes: &[(&str, &str)]) {
    for (name, value) in attributes {
        xattr::set(file, format!("user.oc.{name}"), value.as_bytes()).unwrap();
    }
}

fn pack(file: &Path, attributes: &[(&str, &str)]) {
    let all = attributes
        .iter()
        .map(|(name, value)| (format!("user.oc.{name}"), ByteBuf::from(value.as_bytes())));
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, rmp_serde::to_vec(&all.collect::<BTreeMap<_, _>>()).unwrap()).unwrap();
}

#[tokio::test]
async fn a_whole_opencloud_moves() {
    let (raff, db) = raff().await;
    owner(&raff).await;
    let data = Folder::new();
    let (ida, choir) = ("storage/users/users/id-of-ida", "storage/users/projects/id-of-choir");
    data.write(&format!("{ida}/Trip/plan.txt"), b"plan 2", 2);
    data.write(&format!("{ida}/budget.txt"), b"money", 1);
    data.write(&format!("{ida}/.Trash/files/old.txt"), b"gone", 1);
    let old = "abcdefgh-1.REV.1970-01-02T00:00:00.5Z".split_at(8).1;
    data.write(&format!("{ida}/.oc-nodes/ab/cd/ef/gh/{old}"), b"plan 1", 1);
    // Whoever can open this one may not see what was in it before.
    let secret = old.replace("-1.REV", "-3.REV");
    data.write(&format!("{ida}/.oc-nodes/ab/cd/ef/gh/{secret}"), b"more money", 1);
    data.write(&format!("{choir}/one.txt"), b"song", 1);
    fs::create_dir_all(data.0.join(choir).join(".oc-nodes")).unwrap();

    let at = |path: &str| data.0.join(path);
    write_on(
        &at(ida),
        &[
            ("space.type", "personal"),
            ("space.name", "Ida Lund"),
            ("owner.id", "id-of-ida"),
            ("id", "space-1"),
        ],
    );
    write_on(&at(&format!("{ida}/Trip/plan.txt")), &[("id", "abcdefgh-1")]);
    let trip = at(&format!("{ida}/Trip"));
    let can_edit = "\0t=A:f=:p=txrwaduUqv:c=id-of-ida:e=0\n";
    write_on(
        &trip,
        &[("id", "abcdefgh-2"), ("grant.u:id-of-omar", can_edit), ("fav.id-of-ida", "1")],
    );
    // Too much was written on this one, so OpenCloud moved a part of it into a file.
    write_on(
        &at(&format!("{ida}/budget.txt")),
        &[("id", "abcdefgh-3"), ("metadata_offloaded", "1")],
    );
    let packed = [
        ("md.tags", "summer,money"),
        ("grant.g:id-of-family", "\0t=A:f=g:p=txruq:c=id-of-ida:e=0\n"),
    ];
    pack(&at(&format!("{ida}/.oc-nodes/ab/cd/ef/gh/-3.mpk")), &packed);
    let manages = "\0t=A:f=:p=txrwadCcoOuUPvVq:c=:e=0\n";
    write_on(
        &at(choir),
        &[
            ("space.type", "project"),
            ("space.name", "Choir"),
            ("id", "space-2"),
            ("grant.u:id-of-omar", manages),
        ],
    );

    // Its public links.
    let share = json!({
        "token": "oldtoken2", "resourceId": { "opaqueId": "abcdefgh-2" },
        "permissions": { "permissions": { "initiateFileDownload": true } },
        "expiration": { "seconds": day(50_000).to_string() }, "mtime": { "seconds": "1" },
    });
    let hash = "$2a$04$z9lHEU0cIomYHtJ9ckZFXe0UcgEqutYBCBbVmpgr3DDZkogRb8ale";
    let links = json!({ "x": { "password": hash, "share": share.to_string() } }).to_string();
    let system = "storage/metadata/spaces/js/oncs3";
    data.write(&format!("{system}/blobs/12/34/56/78/-9"), links.as_bytes(), 1);
    let about = [("name", "publicshares.json"), ("blobid", "12345678-9")];
    pack(&at(&format!("{system}/nodes/aa/bb/cc/dd/-1.mpk")), &about);

    let person = |name: &str| json!({ "id": format!("id-of-{name}"), "displayName": name, "mail": format!("{name}@example.com"), "onPremisesSamAccountName": name, "accountEnabled": true });
    let people = json!({ "value": [person("ida"), person("omar")] });
    let groups = json!({ "value": [{ "id": "id-of-family", "displayName": "Family", "members": [person("ida")] }] });
    let read = || opencloud::read(&data.0, &format!("{people}{groups}")).unwrap();

    let done = migrate(&db, read(), all()).await;
    let came = [
        (Part::Accounts, 2),
        (Part::Groups, 1),
        (Part::SharedDrives, 1),
        (Part::Shares, 2),
        (Part::Links, 1),
        (Part::Versions, 1),
        (Part::Starred, 1),
        (Part::Tags, 2),
    ];
    let hidden = "ida: older versions did not come (1), because others can open these files, and could not see older versions there";
    assert_eq!((done.came, done.behind), (BTreeMap::from(came), vec![hidden.to_owned()]));
    assert_eq!((done.files.files, done.files.missing.len()), (3, 0), "{:?}", done.files);
    assert_eq!(access(&db).await, ["Choir: omar 30", "Trip: omar 20", "budget.txt: Family 10"]);
    assert_eq!(versions(&db).await, ["plan.txt of 1970-01-02, old", "plan.txt of 1970-01-03, now"]);
    assert_eq!(open(&raff, "oldtoken2", Some("boat")).await.1["item"]["name"], "Trip");
    let again = migrate(&db, read(), all()).await;
    assert_eq!((again.came, again.files.files), (BTreeMap::new(), 0));
}

#[test]
fn a_wrong_folder_or_a_wrong_file_is_said() {
    let (data, known) = (Folder::new(), nextcloud_known().to_string());
    let why = nextcloud::read(&data.0, &known).err().unwrap();
    assert!(why.contains("Is this the data folder?"), "{why}");
    let why = nextcloud::read(&data.0, "PHP Warning").err().unwrap();
    assert!(why.contains("raff migrate script"), "{why}");
    let why = opencloud::read(&data.0, "Unauthorized").err().unwrap();
    assert!(why.contains("what OpenCloud says"), "{why}");
    let why = opencloud::read(&data.0, r#"{"value":[]}{"value":[]}"#).err().unwrap();
    assert!(why.contains("rclone"), "{why}");
}
