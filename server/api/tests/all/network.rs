//! Raff as a network drive, asked the way file managers and office programs ask.

use std::net::SocketAddr;
use std::time::Duration;

use axkit::axum::Router;
use axkit::axum::body::{Body, Bytes, to_bytes};
use axkit::axum::extract::ConnectInfo;
use axkit::axum::http::{HeaderMap, Request, StatusCode, header};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use futures_util::{StreamExt, stream};
use raff_db::{Db, testing};
use serde_json::json;
use tokio::sync::oneshot::{self, Receiver};
use tokio::time::sleep;
use tower::ServiceExt;

use crate::browser::Browser;
use crate::bundles::all_good;
use crate::sharing::three;

const MINE: &str = "/dav/My%20files";
const LOCK: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<D:lockinfo xmlns:D="DAV:"><D:lockscope><D:exclusive/></D:lockscope>
<D:locktype><D:write/></D:locktype><D:owner><D:href>Writer</D:href></D:owner></D:lockinfo>"#;

/// A program on somebody's computer.
#[derive(Clone)]
struct Program {
    raff: Router,
    password: String,
}

impl Browser {
    async fn program(&mut self, name: &str) -> Program {
        let new = self.must("POST", "/api/programs", json!({ "name": name })).await;
        Program { raff: self.raff(), password: new["password"].as_str().unwrap().into() }
    }
}

impl Program {
    async fn ask(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: impl Into<Body>,
    ) -> (StatusCode, HeaderMap, Bytes) {
        let path = if path.starts_with('/') { path.into() } else { format!("{MINE}/{path}") };
        let login = BASE64_STANDARD.encode(format!("somebody:{}", self.password));
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .extension(ConnectInfo(SocketAddr::from(([203, 0, 113, 9], 40000))))
            .header(header::HOST, "files.example.com")
            .header(header::USER_AGENT, "gvfs/1.58")
            .header(header::AUTHORIZATION, format!("Basic {login}"));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let answer = self.raff.clone().oneshot(request.body(body.into()).unwrap()).await.unwrap();
        let (parts, body) = answer.into_parts();
        (parts.status, parts.headers, to_bytes(body, usize::MAX).await.unwrap())
    }

    async fn does(&self, method: &str, path: &str, headers: &[(&str, &str)]) -> u16 {
        self.ask(method, path, headers, Body::empty()).await.0.as_u16()
    }

    async fn put(&self, path: &str, headers: &[(&str, &str)], bytes: &str) -> u16 {
        let length = bytes.len().to_string();
        let headers = [headers, &[("content-length", &length)]].concat();
        self.ask("PUT", path, &headers, bytes.to_owned()).await.0.as_u16()
    }

    async fn read(&self, path: &str) -> String {
        let (status, _, bytes) = self.ask("GET", path, &[], Body::empty()).await;
        if status.is_success() {
            String::from_utf8(bytes.to_vec()).unwrap()
        } else {
            status.as_u16().to_string()
        }
    }

    /// The addresses in a folder, without the folder itself.
    async fn list(&self, path: &str) -> Vec<String> {
        let (status, _, xml) = self.ask("PROPFIND", path, &[("depth", "1")], Body::empty()).await;
        assert_eq!(status, StatusCode::MULTI_STATUS, "{xml:?}");
        let xml = String::from_utf8(xml.to_vec()).unwrap();
        let hrefs = xml.split("<D:href>").skip(2);
        hrefs.map(|rest| rest.split("</D:href>").next().unwrap().to_owned()).collect()
    }

    /// Locks a file, and gets the key for it.
    async fn lock(&self, path: &str) -> Result<String, u16> {
        let headers = [("depth", "0"), ("timeout", "Second-600"), ("content-type", "text/xml")];
        let (status, headers, _) = self.ask("LOCK", path, &headers, LOCK).await;
        if !status.is_success() {
            return Err(status.as_u16());
        }
        let token = headers["lock-token"].to_str().unwrap();
        Ok(token.trim_matches(['<', '>']).to_owned())
    }
}

async fn nothing_waits(db: &Db) {
    // What broke off is thrown away beside the answer.
    let mut tries = 0;
    while testing::count(db, "select count(*) from stored_files where saved_at is null").await > 0 {
        tries += 1;
        assert!(tries < 200, "something is still arriving");
        sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_file_manager_does_everything() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    let files = ida.program("Files on my laptop").await;
    assert_eq!(files.list("/dav/").await, ["/dav/My%20files/"]);

    assert_eq!(files.does("MKCOL", "Trip", &[]).await, 201);
    assert_eq!(files.does("MKCOL", "Trip", &[]).await, 405);
    assert_eq!(files.does("MKCOL", "nowhere/Trip", &[]).await, 409);
    assert_eq!(files.put("Trip/plan.txt", &[("x-oc-mtime", "1700000000")], "one").await, 201);
    assert_eq!(files.put("Trip/plan.txt", &[], "two two").await, 204);
    assert_eq!(files.put("nowhere/plan.txt", &[], "two").await, 409);
    assert_eq!(files.list("Trip").await, ["/dav/My%20files/Trip/plan.txt"]);
    assert_eq!(files.read("Trip/plan.txt").await, "two two");
    // Some programs want it packed.
    let packed = [("depth", "1"), ("accept-encoding", "gzip")];
    let (_, headers, bytes) = files.ask("PROPFIND", "Trip", &packed, Body::empty()).await;
    assert!(headers["content-encoding"] == "gzip" && bytes.starts_with(&[0x1f, 0x8b]));
    let part = files.ask("GET", "Trip/plan.txt", &[("range", "bytes=4-")], Body::empty()).await;
    assert_eq!((part.0, &part.2[..]), (StatusCode::PARTIAL_CONTENT, &b"two"[..]));
    let (_, head, empty) = files.ask("HEAD", "Trip/plan.txt", &[], Body::empty()).await;
    assert_eq!((&head["content-length"], empty.len()), (&"7".parse().unwrap(), 0));

    // It is the same file for the website, with both versions.
    let trip = ida.id_in(&top, "Trip").await;
    let plan = ida.id_in(&trip, "plan.txt").await;
    assert_eq!(ida.versions(&plan).await.len(), 2);

    let to = ("destination", "https://files.example.com/dav/My%20files/Trip/new%20plan.txt");
    assert_eq!(files.does("MOVE", "Trip/plan.txt", &[to]).await, 201);
    let to = ("destination", "/dav/My%20files/Trip%202");
    assert_eq!(files.does("COPY", "Trip", &[to]).await, 201);
    assert_eq!(files.read("Trip%202/new%20plan.txt").await, "two two");
    assert_eq!(ida.id_in(&trip, "new plan.txt").await, plan);

    // Into the trash, and back from there.
    assert_eq!(files.does("DELETE", "Trip", &[]).await, 204);
    assert_eq!(files.read("Trip/new%20plan.txt").await, "404");
    assert_eq!(ida.names(&top).await, ["Trip 2"]);
    ida.must("POST", &format!("/api/items/{trip}/restore"), json!({})).await;
    assert_eq!(files.read("Trip/new%20plan.txt").await, "two two");
    all_good(&db).await;
}

#[tokio::test]
async fn the_lists_at_the_top_stay_as_they_are() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let id_ida = testing::id_of(&db, "ida").await.to_string();
    for name in ["Family", "My files", "a/b"] {
        let (_, top) = sam.add_drive(name, None).await;
        sam.give(&top, "person", &id_ida, "edit").await;
    }
    let top = leo.top().await;
    let photos = leo.add_folder(&top, "Photos").await;
    leo.upload(&photos, &[("boat.jpg", "boat")]).await;
    let letter =
        leo.upload(&top, &[("letter", "dear")]).await[0]["id"].as_str().unwrap().to_owned();
    leo.give(&photos, "person", &id_ida, "view").await;
    leo.give(&letter, "person", &id_ida, "edit").await;

    let ida = ida.program("Files").await;
    let mut all = ida.list("/dav").await;
    all.sort();
    // One of them has a name that is taken, so a bit of its ID stands behind it.
    let same = all.iter().find(|name| name.contains("%28")).unwrap().clone();
    let (same, _) = same.trim_start_matches("/dav/").split_once("%20%28").unwrap();
    assert_eq!(same, "My%20files");
    all.retain(|name| !name.contains("%28"));
    let names = ["Family", "My%20files", "Shared%20with%20me", "a-b"];
    assert_eq!(all, names.map(|name| format!("/dav/{name}/")));
    assert_eq!(ida.put("/dav/Family/hello", &[], "hello").await, 201);
    assert_eq!(ida.read("/dav/Family/hello").await, "hello");

    let shared = "/dav/Shared%20with%20me";
    let list = ida.list(shared).await;
    assert_eq!(list, [format!("{shared}/Photos/"), format!("{shared}/letter")]);
    assert_eq!(ida.read(&format!("{shared}/Photos/boat.jpg")).await, "boat");
    assert_eq!(ida.put(&format!("{shared}/Photos/new"), &[], "new").await, 403);
    assert_eq!(ida.does("DELETE", &format!("{shared}/Photos/boat.jpg"), &[]).await, 403);
    // She may change this one file, but not what is beside it.
    assert_eq!(ida.put(&format!("{shared}/letter"), &[], "dear Ida").await, 204);
    assert_eq!(leo.download(&letter).await, "dear Ida");

    for (method, path) in [
        ("DELETE", "/dav/Family"),
        ("DELETE", "/dav/My%20files"),
        ("DELETE", shared),
        ("DELETE", "/dav/"),
        ("MKCOL", "/dav/New"),
        ("PUT", "/dav/new"),
        ("PUT", "/dav/Shared%20with%20me/new"),
    ] {
        let status = ida.does(method, path, &[]).await;
        assert!((400..500).contains(&status), "{method} {path}: {status}");
    }
    let to = [("destination", "/dav/Shared%20with%20me/x")];
    assert_eq!(ida.does("MOVE", "/dav/Family/hello", &to).await, 403);
    assert_eq!(ida.read("/dav/Nobody/x").await, "404");
}

#[tokio::test]
async fn the_password_opens_the_drive_and_nothing_else() {
    let (_, mut ida, _, db, raff) = three().await;
    let program = ida.program("Writer").await;
    ida.program("Another one").await;
    assert_eq!(program.does("PROPFIND", "/dav/", &[]).await, 207);

    // Not as a cookie, and not as a key for the API.
    let mut thief = Browser::new(&raff);
    thief.cookies.insert("__Host-raff".into(), program.password.clone());
    assert_eq!(thief.get("/api/drives").await.0, StatusCode::UNAUTHORIZED);
    let bearer = format!("Bearer {}", program.password);
    let headers = [("authorization", &*bearer)];
    let asked = thief.ask("GET", "/api/drives", &headers, Body::empty()).await;
    assert_eq!(asked.0, StatusCode::UNAUTHORIZED);
    // And the key of a browser does not open the drive.
    let mut wrong = program.clone();
    wrong.password = ida.cookies["__Host-raff"].clone();
    assert_eq!(wrong.does("PROPFIND", "/dav/", &[]).await, 401);

    // Typed in another way it is the same one.
    let mut typed = program.clone();
    typed.password = program.password.to_uppercase();
    assert_eq!(typed.does("PROPFIND", "/dav/", &[]).await, 207);

    // It does not end by itself, and it is out with its next request when she cancels it.
    testing::run(&db, "update sessions set last_used_at = now() - interval '3 years'").await;
    ida.get("/api/devices").await;
    assert_eq!(program.does("PROPFIND", "/dav/", &[]).await, 207);
    let devices = ida.get("/api/devices").await.1;
    let line = devices.as_array().unwrap().iter().find(|line| line["name"] == "Writer").unwrap();
    assert_eq!(line["kind"], "webdav");
    ida.must("DELETE", &format!("/api/devices/{}", line["id"].as_str().unwrap()), json!(null))
        .await;
    let (status, headers, _) = program.ask("GET", "x", &[], Body::empty()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers["www-authenticate"].to_str().unwrap().starts_with("Basic "));

    // Nobody can try passwords all day.
    let mut last = 0;
    for _ in 0..1100 {
        last = program.does("PROPFIND", "/dav/", &[]).await;
        if last == 429 {
            break;
        }
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn a_browser_gets_nothing_here() {
    let (_, mut ida, _, _, _) = three().await;
    let program = ida.program("Files").await;
    assert_eq!(program.put("page.html", &[], "<script>").await, 201);
    let look = [("sec-fetch-mode", "navigate"), ("sec-fetch-site", "none")];
    let (status, headers, _) = program.ask("GET", "page.html", &look, Body::empty()).await;
    assert_eq!(
        (status.as_u16(), &headers["location"]),
        (303, &"/settings#programs".parse().unwrap())
    );
    let script = [("sec-fetch-mode", "cors"), ("sec-fetch-site", "cross-site")];
    assert_eq!(program.does("DELETE", "page.html", &script).await, 403);
    assert_eq!(program.read("page.html").await, "<script>");
}

#[tokio::test]
async fn two_people_do_not_overwrite_each_other() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let top = ida.top().await;
    let work = ida.add_folder(&top, "Work").await;
    let id_leo = testing::id_of(&db, "leo").await.to_string();
    ida.give(&work, "person", &id_leo, "edit").await;
    let (ida, leo) = (ida.program("Writer").await, leo.program("Calc").await);
    let (hers, his) = ("Work/text.odt", "/dav/Shared%20with%20me/Work/text.odt");
    assert_eq!(ida.put(hers, &[], "one").await, 201);

    // The same file has another path for him, and is locked there too.
    let key = ida.lock(hers).await.unwrap();
    assert_eq!(leo.lock(his).await, Err(423));
    assert_eq!(leo.put(his, &[], "his").await, 423);
    assert_eq!(leo.does("DELETE", his, &[]).await, 423);
    assert_eq!(leo.does("DELETE", "/dav/Shared%20with%20me/Work", &[]).await, 423);
    let to = [("destination", "/dav/Shared%20with%20me/Work/other")];
    assert_eq!(leo.does("MOVE", his, &to).await, 423);
    // Knowing her key does not help him.
    let hold = format!("(<{key}>)");
    assert_eq!(leo.put(his, &[("if", &hold)], "his").await, 423);
    assert_eq!(leo.read(his).await, "one");
    let (_, _, xml) = leo.ask("PROPFIND", his, &[("depth", "0")], Body::empty()).await;
    let xml = String::from_utf8(xml.to_vec()).unwrap();
    assert!(xml.contains("Writer") && xml.contains("Shared%20with%20me/Work/text.odt"), "{xml}");

    // She needs it herself, saves, keeps it a while longer, and lets it go.
    assert_eq!(ida.put(hers, &[], "two").await, 423);
    assert_eq!(ida.put(hers, &[("if", &hold)], "two").await, 204);
    // The same key in a longer condition, with the version she knows. The last part is never true.
    let (_, headers, _) = ida.ask("HEAD", hers, &[], Body::empty()).await;
    let tag = headers["etag"].to_str().unwrap();
    let long = format!("(<{key}> [{tag}]) (Not <DAV:no-lock> [\"other\"])");
    assert_eq!(ida.put(hers, &[("if", &long)], "two").await, 204);
    let wrong = format!("(<{key}> [\"other\"])");
    assert_eq!(ida.put(hers, &[("if", &wrong)], "three").await, 412);
    let again = [("if", &*hold), ("timeout", "Second-600")];
    assert_eq!(ida.does("LOCK", hers, &again).await, 200);
    let token = format!("<{key}>");
    assert_eq!(leo.does("UNLOCK", his, &[("lock-token", &token)]).await / 100, 4);
    assert_eq!(ida.does("UNLOCK", hers, &[("lock-token", &token)]).await, 204);
    assert_eq!(leo.put(his, &[], "his").await, 204);

    // A program that crashed does not lock a file for ever.
    leo.lock(his).await.unwrap();
    assert_eq!(ida.put(hers, &[], "hers").await, 423);
    testing::run(&db, "update locks set ends_at = now() - interval '1 second'").await;
    assert_eq!(ida.put(hers, &[], "hers").await, 204);

    // A locked folder counts for everything in it, also for what is not there yet.
    let headers = [("depth", "infinity"), ("content-type", "text/xml")];
    assert_eq!(ida.ask("LOCK", "Work", &headers, LOCK).await.0, StatusCode::OK);
    assert_eq!(leo.put("/dav/Shared%20with%20me/Work/new", &[], "new").await, 423);
    assert_eq!(leo.put(his, &[], "his").await, 423);
    assert_eq!(leo.lock(his).await, Err(423));
}

#[tokio::test]
async fn of_two_at_the_same_moment_only_one_gets_the_lock() {
    let (_, mut ida, _, _, _) = three().await;
    let (one, two) = (ida.program("One").await, ida.program("Two").await);
    assert_eq!(one.put("text", &[], "text").await, 201);
    for name in ["text", "not-there-yet"] {
        let both = tokio::join!(one.lock(name), two.lock(name));
        assert!(both.0.is_ok() != both.1.is_ok(), "{name}: {both:?}");
    }
    assert_eq!(one.read("not-there-yet").await, "");
}

#[tokio::test]
async fn an_office_program_saves_beside_it_and_then_replaces_it() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    let text = ida.upload(&top, &[("text.odt", "one")]).await[0]["id"].as_str().unwrap().to_owned();
    ida.must("PUT", &format!("/api/items/{text}/link"), json!({})).await;
    let program = ida.program("Writer").await;
    assert_eq!(program.put("lu123.tmp", &[], "two").await, 201);
    let to = [("destination", "/dav/My%20files/text.odt"), ("overwrite", "T")];
    assert_eq!(program.does("MOVE", "lu123.tmp", &to).await, 204);
    // The same file, with its link and what was in it before.
    assert_eq!(ida.names(&top).await, ["text.odt"]);
    assert_eq!(ida.id_in(&top, "text.odt").await, text);
    assert_eq!(ida.download(&text).await, "two");
    assert_eq!(ida.versions(&text).await.len(), 2);
    // Only if it says so.
    assert_eq!(program.put("lu456.tmp", &[], "three").await, 201);
    let to = [("destination", "/dav/My%20files/text.odt"), ("overwrite", "F")];
    assert_eq!(program.does("MOVE", "lu456.tmp", &to).await, 412);
    assert_eq!(program.read("text.odt").await, "two");
    all_good(&db).await;
}

#[tokio::test]
async fn only_whole_files_are_saved() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    let program = ida.program("Files").await;
    assert_eq!(program.put("text", &[], "one").await, 201);
    // The connection breaks in the middle, with and without a word before.
    let half = || {
        let parts = [Ok("ha"), Err(std::io::Error::from(std::io::ErrorKind::ConnectionReset))];
        Body::from_stream(stream::iter(parts))
    };
    for headers in [&[("content-length", "10")][..], &[]] {
        for name in ["text", "new"] {
            let (status, ..) = program.ask("PUT", name, headers, half()).await;
            assert!(!status.is_success(), "{name}: {status}");
        }
    }
    let (short, ..) = program.ask("PUT", "text", &[("content-length", "10")], "short").await;
    assert!(!short.is_success());
    let part = [("content-range", "bytes 0-2/10")];
    assert_eq!(program.put("text", &part, "two").await, 501);
    assert_eq!(program.read("text").await, "one");
    assert_eq!(ida.names(&top).await, ["text"]);

    // Of unknown length, as `curl -T -` sends it.
    let parts = stream::iter([Ok::<_, std::io::Error>("in "), Ok("parts")]);
    let (status, ..) = program.ask("PUT", "new", &[], Body::from_stream(parts)).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(program.read("new").await, "in parts");
    assert_eq!(program.put("empty", &[], "").await, 201);
    assert_eq!(program.read("empty").await, "");
    nothing_waits(&db).await;
    all_good(&db).await;
}

#[tokio::test]
async fn who_saves_over_a_newer_version_is_told() {
    let (_, mut ida, _, _, _) = three().await;
    let program = ida.program("Files").await;
    assert_eq!(program.put("text", &[], "one").await, 201);
    let tag = async || {
        let (_, headers, _) = program.ask("HEAD", "text", &[], Body::empty()).await;
        headers["etag"].to_str().unwrap().to_owned()
    };
    let first = tag().await;
    assert_eq!(program.put("text", &[("if-match", &first)], "two").await, 204);
    assert_eq!(program.put("text", &[("if-match", &first)], "three").await, 412);
    assert_eq!(program.put("text", &[("if-none-match", "*")], "three").await, 412);
    assert_eq!(program.read("text").await, "two");
}

#[tokio::test]
async fn it_must_fit() {
    let (mut sam, mut ida, _, db, _) = three().await;
    let id_ida = testing::id_of(&db, "ida").await.to_string();
    let (_, top) = sam.add_drive("Small", Some(1000)).await;
    sam.give(&top, "person", &id_ida, "edit").await;
    let program = ida.program("Files").await;
    assert_eq!(program.put("/dav/Small/a", &[], &"a".repeat(900)).await, 201);
    assert_eq!(program.put("/dav/Small/b", &[], &"b".repeat(900)).await, 507);
    let ask = r#"<propfind xmlns="DAV:"><prop><quota-available-bytes/><quota-used-bytes/></prop></propfind>"#;
    let (_, _, xml) = program.ask("PROPFIND", "/dav/Small", &[("depth", "0")], ask).await;
    let xml = String::from_utf8(xml.to_vec()).unwrap();
    assert!(xml.contains("available-bytes>100<") && xml.contains("used-bytes>900<"), "{xml}");
}

#[tokio::test]
async fn names_from_everywhere() {
    let (_, mut ida, _, _, _) = three().await;
    let top = ida.top().await;
    let program = ida.program("Files").await;
    let names = ["رفّ.txt", "50 % & more?#.txt", "a+b;c=d.txt", "日本.txt", "caf\u{e9}.txt"];
    for name in names {
        let path = percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC);
        assert_eq!(program.put(&path.to_string(), &[], name).await, 201, "{name}");
        assert_eq!(program.read(&path.to_string()).await, name);
    }
    // A Mac writes the same letter as two.
    assert_eq!(program.read("cafe%CC%81.txt").await, "caf\u{e9}.txt");
    let mut here = ida.names(&top).await;
    here.sort();
    let mut names = names.map(String::from);
    names.sort();
    assert_eq!(here, names);
    let listed = program.list("").await;
    assert_eq!(listed.len(), names.len());
    for path in listed {
        assert!(!program.read(&path).await.starts_with("404"), "{path}");
    }
    assert_eq!(program.put("..%2Fescape", &[], "x").await / 100, 4);
}

#[tokio::test]
async fn questions_that_make_no_sense() {
    let (_, mut ida, _, _, _) = three().await;
    let program = ida.program("Files").await;
    assert_eq!(program.put("text", &[], "one").await, 201);
    for broken in
        ["(<urn:uuid:never-ends", "([\"never", "<", "(", ")", "Not", "(<a:b> [\"c\"", "<x> (<a:b>)"]
    {
        let status = program.put("text", &[("if", broken)], "two").await;
        assert!((400..500).contains(&status), "{broken}: {status}");
    }
    assert_eq!(program.read("text").await, "one");
    let (_, headers, _) = program.ask("OPTIONS", "text", &[], Body::empty()).await;
    assert_eq!(headers["dav"], "1, 2, 3");
    // Windows wants to keep these three with every file, others something of their own.
    let ask = |name: &str, value: &str| {
        format!(
            r#"<D:propertyupdate xmlns:D="DAV:" xmlns:Z="urn:schemas-microsoft-com:"><D:set><D:prop>
            <Z:{name}>{value}</Z:{name}></D:prop></D:set></D:propertyupdate>"#
        )
    };
    let day = "Tue, 14 Nov 2023 22:13:20 GMT";
    for (name, value, status) in [
        ("Win32LastModifiedTime", day, 200),
        ("Win32FileAttributes", "00000020", 200),
        ("Mine", "x", 403),
    ] {
        let (all, _, xml) = program.ask("PROPPATCH", "text", &[], ask(name, value)).await;
        let xml = String::from_utf8(xml.to_vec()).unwrap();
        assert!(all == 207 && xml.contains(&format!(" {status} ")), "{name}: {all} {xml}");
    }
    let (_, headers, _) = program.ask("HEAD", "text", &[], Body::empty()).await;
    assert_eq!(headers["last-modified"], day);
}

/// What is in the way only goes away if the new one really comes.
#[tokio::test]
async fn nothing_is_lost_by_copies_and_moves() {
    let (_, mut ida, _, db, _) = three().await;
    let top = ida.top().await;
    let program = ida.program("Files").await;
    let to = |path: &str| [("destination", format!("{MINE}/{path}"))];
    let does = async |method: &str, from: &str, path: &str| {
        let [(name, path)] = to(path);
        program.does(method, from, &[(name, &path)]).await
    };
    for folder in ["Work", "Work/Inside", "Other"] {
        assert_eq!(program.does("MKCOL", folder, &[]).await, 201);
    }
    for (path, text) in [("Work/one", "one"), ("Work/Inside/two", "two"), ("Other/three", "three")]
    {
        assert_eq!(program.put(path, &[], text).await, 201);
    }
    assert_eq!(program.put("text", &[], "text").await, 201);
    // Onto itself, with another address for the same place, and into each other.
    for (from, path) in [
        ("Work", "Work"),
        ("Work/", "Work"),
        ("Work", "Work/"),
        ("Work", "%57ork"),
        ("Work", "//Work"),
        ("Work", "Work/Inside"),
        ("Work/Inside", "Work"),
        ("Work/one", "Work"),
        ("text", "%74ext"),
    ] {
        for method in ["MOVE", "COPY"] {
            let status = does(method, from, path).await;
            assert!((400..500).contains(&status), "{method} {from} to {path}: {status}");
            let all = [("Work/one", "one"), ("Work/Inside/two", "two"), ("text", "text")];
            for (path, text) in all {
                assert_eq!(program.read(path).await, text, "after {method} {from} to {path}");
            }
        }
    }
    // Only the folder itself, onto a file.
    let [(name, path)] = to("text");
    let alone = [("depth", "0"), (name, &*path)];
    assert_eq!(program.does("COPY", "Work", &alone).await, 403);
    assert_eq!(program.read("text").await, "text");

    // And if it works, then the old folder is in the trash with everything.
    let other = ida.id_in(&top, "Other").await;
    assert_eq!(does("COPY", "Work", "Other").await, 204);
    assert_eq!(program.read("Other/Inside/two").await, "two");
    assert_eq!(program.read("Other/three").await, "404");
    ida.must("POST", &format!("/api/items/{other}/restore"), json!({})).await;
    assert_eq!(does("MOVE", "Work", "Other").await, 204);
    assert_eq!(program.read("Work/one").await, "404");
    assert_eq!(does("MOVE", "text", "Other").await, 204);
    assert_eq!(program.read("Other").await, "text");

    // A copy over a file is its newest version, with the date of the original.
    let dated = [("x-oc-mtime", "1700000000")];
    assert_eq!(program.put("new", &dated, "new").await, 201);
    assert_eq!(program.put("old", &[], "old").await, 201);
    let old = ida.id_in(&top, "old").await;
    assert_eq!(does("COPY", "new", "old").await, 204);
    assert_eq!(ida.id_in(&top, "old").await, old);
    assert_eq!((ida.download(&old).await, ida.versions(&old).await.len()), ("new".into(), 2));
    assert_eq!(program.read("new").await, "new");
    let (_, headers, _) = program.ask("HEAD", "old", &[], Body::empty()).await;
    assert_eq!(headers["last-modified"], "Tue, 14 Nov 2023 22:13:20 GMT");
    // What was in a file before it was emptied stays in the trash.
    assert_eq!(program.put("new", &[], "").await, 204);
    let new = ida.id_in(&top, "new").await;
    assert_eq!(does("MOVE", "new", "old").await, 204);
    ida.must("POST", &format!("/api/items/{new}/restore"), json!({})).await;
    assert_eq!(ida.versions(&new).await.len(), 2);
    all_good(&db).await;
}

#[tokio::test]
async fn a_lock_does_what_a_program_expects() {
    let (_, mut ida, _, db, _) = three().await;
    let program = ida.program("Writer").await;
    assert_eq!(program.put("text", &[], "one").await, 201);
    let key = program.lock("text").await.unwrap();
    let hold = format!("(<{key}>)");
    assert_eq!(program.put("text", &[("if", &hold)], "two").await, 204);
    // It is over, and somebody else could have changed the file since then.
    testing::run(&db, "update locks set ends_at = now() - interval '1 second'").await;
    assert_eq!(program.put("text", &[("if", &hold)], "three").await, 412);
    assert_eq!(program.read("text").await, "two");

    // Only this folder is locked: what is in it can change, but not its list.
    assert_eq!(program.does("MKCOL", "Work", &[]).await, 201);
    assert_eq!(program.put("Work/text", &[], "one").await, 201);
    let key = program.lock("Work").await.unwrap();
    let hold = format!("<{MINE}/Work> (<{key}>)");
    let to = [("destination", "/dav/My%20files/other")];
    assert_eq!(program.put("Work/text", &[], "two").await, 204);
    assert_eq!(program.put("Work/new", &[], "new").await, 423);
    assert_eq!(program.does("DELETE", "Work/text", &[]).await, 423);
    assert_eq!(program.does("MOVE", "Work/text", &to).await, 423);
    assert_eq!(program.put("Work/new", &[("if", &hold)], "new").await, 201);
    assert_eq!(program.does("DELETE", "Work/new", &[("if", &hold)]).await, 204);

    // The empty file of a lock never takes the place of one that just arrives.
    for number in 0..20 {
        let name = format!("race {number}").replace(' ', "%20");
        let (lock, saved) = tokio::join!(program.lock(&name), program.put(&name, &[], "text"));
        let text = program.read(&name).await;
        assert_eq!(text == "text", saved < 300, "{lock:?} {saved} {text}");
    }
}

/// A file whose second half comes when somebody says so.
fn slow(go: Receiver<()>) -> Body {
    let end = async { go.await.map(|()| "slow").map_err(std::io::Error::other) };
    Body::from_stream(stream::once(async { Ok("very ") }).chain(stream::once(end)))
}

#[tokio::test]
async fn a_lot_can_happen_while_a_big_file_comes() {
    let (_, mut ida, _, db, _) = three().await;
    let (one, two) = (ida.program("One").await, ida.program("Two").await);
    let (go, wait) = oneshot::channel();
    let ((status, ..), ()) =
        tokio::join!(one.ask("PUT", "new", &[("if-none-match", "*")], slow(wait)), async {
            sleep(Duration::from_millis(50)).await;
            assert_eq!(two.put("new", &[], "first").await, 201);
            go.send(()).unwrap();
        });
    assert_eq!((status.as_u16(), &*one.read("new").await), (412, "first"));

    let (go, wait) = oneshot::channel();
    let ((status, ..), ()) = tokio::join!(one.ask("PUT", "new", &[], slow(wait)), async {
        sleep(Duration::from_millis(50)).await;
        two.lock("new").await.unwrap();
        go.send(()).unwrap();
    });
    assert_eq!((status.as_u16(), &*one.read("new").await), (423, "first"));

    let (go, wait) = oneshot::channel();
    let ((status, ..), ()) = tokio::join!(one.ask("PUT", "other", &[], slow(wait)), async {
        sleep(Duration::from_millis(1100)).await;
        testing::run(&db, "delete from sessions where name = 'One'").await;
        go.send(()).unwrap();
    });
    assert_eq!((status.as_u16(), &*two.read("other").await), (401, "404"));
    nothing_waits(&db).await;
}

#[tokio::test]
async fn the_same_name_twice_never_means_another_one() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let id_ida = testing::id_of(&db, "ida").await.to_string();
    let ida = ida.program("Files").await;
    let shared = "/dav/Shared%20with%20me";
    for (who, text) in [(&mut sam, "sam"), (&mut leo, "leo")] {
        let top = who.top().await;
        let file = who.upload(&top, &[("plan.txt", text)]).await[0]["id"].clone();
        who.give(file.as_str().unwrap(), "person", &id_ida, "edit").await;
    }
    let both = ida.list(shared).await;
    let mut texts = vec![];
    for path in &both {
        assert!(path.contains("/plan%20%28") && path.ends_with("%29.txt"), "{path}");
        texts.push(ida.read(path).await);
    }
    texts.sort();
    assert_eq!(texts, ["leo", "sam"]);
    // One goes. The address of the other one does not suddenly lead there.
    assert_eq!(ida.read(&format!("{shared}/plan.txt")).await, "404");
    testing::run(&db, "delete from access").await;
    assert_eq!(ida.read(&both[0]).await, "404");
}

#[tokio::test]
async fn strange_dates_and_names() {
    let (_, mut ida, _, _, _) = three().await;
    let top = ida.top().await;
    ida.upload(&top, &[(r"a\b.txt", "text")]).await;
    let program = ida.program("Files").await;
    for (name, at) in [("old", "-1000000000"), ("first", "0"), ("late", "253402300799")] {
        let (status, _, body) =
            program.ask("PUT", name, &[("content-length", "4"), ("x-oc-mtime", at)], "text").await;
        assert_eq!(status, 201, "{at} {body:?}");
        assert_eq!(program.read(name).await, "text");
    }
    let all = program.list("").await;
    assert_eq!(all.len(), 4, "{all:?}");
    // Some programs take that sign for a folder, so they see a wide one.
    let strange = all.iter().find(|path| path.contains("%EF%BC%BC")).unwrap();
    assert_eq!(program.read(strange).await, "text");
    assert_eq!(program.put(strange, &[], "two").await, 204);
    let to = [("destination", "/dav/My%20files/plain")];
    assert_eq!(program.does("MOVE", strange, &to).await, 201);
    let date = |day: &str| {
        format!(
            r#"<D:propertyupdate xmlns:D="DAV:" xmlns:Z="urn:schemas-microsoft-com:"><D:set><D:prop>
            <Z:Win32LastModifiedTime>{day}</Z:Win32LastModifiedTime></D:prop></D:set>
            </D:propertyupdate>"#
        )
    };
    for day in ["Fri, 31 Dec 9999 23:59:59 GMT", "Mon, 01 Jan 1601 00:00:00 GMT", "never"] {
        let (status, ..) = program.ask("PROPPATCH", "plain", &[], date(day)).await;
        assert!(status.as_u16() < 500, "{day}: {status}");
        assert_eq!(program.list("").await.len(), 4);
        assert_eq!(program.read("plain").await, "two");
    }
}
