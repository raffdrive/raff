//! Mails, with a mail server that only writes down what it gets.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use axkit::axum::http::StatusCode;
use raff_api::mail::{MailServer, Post, Security};
use raff_api::telling::Telling;
use raff_core::vault::Vault;
use raff_db::news::{self, NewsKind};
use raff_db::{Db, testing};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

use crate::browser::{Browser, PASSWORD, person};
use crate::sharing::three;

/// Takes all mails, except those to somebody called "gone" or "full".
#[derive(Clone, Default)]
struct Fake {
    port: u16,
    mails: Arc<Mutex<Vec<String>>>,
    is_broken: Arc<AtomicBool>,
}

impl Fake {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fake = Self { port: listener.local_addr().unwrap().port(), ..Self::default() };
        let one = fake.clone();
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let one = one.clone();
                tokio::spawn(async move { one.talk(stream).await });
            }
        });
        fake
    }

    async fn talk(&self, stream: TcpStream) -> std::io::Result<()> {
        let mut stream = BufReader::new(stream);
        if self.is_broken.load(Relaxed) {
            return Ok(());
        }
        stream.write_all(b"220 hello\r\n").await?;
        let (mut line, mut mail) = (String::new(), None);
        while stream.read_line(&mut line).await? > 0 {
            if let Some(text) = &mut mail {
                if line == ".\r\n" {
                    self.mails.lock().unwrap().push(std::mem::take(text));
                    mail = None;
                    stream.write_all(b"250 thanks\r\n").await?;
                } else {
                    *text += &line;
                }
            } else {
                let answer: &[u8] = match &line {
                    line if line.starts_with("RCPT TO:<gone") => b"550 nobody here\r\n",
                    line if line.starts_with("RCPT TO:<full") => b"452 no room\r\n",
                    line if line.starts_with("DATA") => {
                        mail = Some(String::new());
                        b"354 go on\r\n"
                    }
                    _ => b"250 fine\r\n",
                };
                stream.write_all(answer).await?;
            }
            line.clear();
        }
        Ok(())
    }

    /// What came since the last time, each as one line without the lines that a mail breaks.
    fn take(&self) -> Vec<String> {
        let mails = std::mem::take(&mut *self.mails.lock().unwrap());
        mails.into_iter().map(|mail| mail.replace("=\r\n", "").replace("=3D", "=")).collect()
    }

    fn settings(&self) -> Value {
        json!({ "host": "127.0.0.1", "port": self.port, "security": "none", "from": "raff@example.com" })
    }

    /// Everything that is new, as if it were a minute old.
    async fn tell(&self, db: &Db) -> bool {
        testing::run(db, "update news set at = at - interval '1 minute'").await;
        let vault = Vault::open(env!("CARGO_TARGET_TMPDIR").as_ref()).unwrap();
        let server = MailServer {
            host: "127.0.0.1".into(),
            port: Some(self.port),
            security: Security::None,
            from: "raff@example.com".into(),
            ..MailServer::default()
        };
        Telling { db: db.clone(), post: Post::new(vault, server) }.all().await.unwrap()
    }
}

#[tokio::test]
async fn an_admin_says_which_mail_server() {
    let (mut sam, mut ida, _, db, _) = three().await;
    let fake = Fake::start().await;
    let path = "/api/admin/mail";
    assert_eq!(ida.get(path).await.0, StatusCode::FORBIDDEN);
    assert_eq!(sam.get(path).await.1["server"], Value::Null);
    assert_eq!(ida.get("/api/news/mails").await.1["isPossible"], json!(false));

    // One that does not work is not taken.
    fake.is_broken.store(true, Relaxed);
    let (status, why) = sam.send("PUT", path, fake.settings()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{why}");
    assert_eq!(sam.get(path).await.1["server"], Value::Null);
    fake.is_broken.store(false, Relaxed);
    let mut wrong = fake.settings();
    wrong["host"] = json!("mail.example.invalid");
    let why = sam.send("PUT", path, wrong).await.1.to_string();
    assert!(why.contains("There is no server called mail.example.invalid."), "{why}");
    sam.must("PUT", path, fake.settings()).await;
    let [mail] = &fake.take()[..] else { panic!("no mail") };
    assert!(
        mail.contains("To: Sam <sam@example.com>") || mail.contains("Sam@example.com"),
        "{mail}"
    );
    let now = sam.get(path).await.1;
    assert_eq!((&now["server"]["host"], &now["trouble"]), (&json!("127.0.0.1"), &Value::Null));
    assert_eq!(ida.get("/api/news/mails").await.1["isPossible"], json!(true));

    // Invitations go out by themselves. If one cannot, there is still the link.
    let mut invite = async |email: &str| {
        let new = json!({ "name": "Max", "email": email, "isAdmin": false });
        sam.must("POST", "/api/admin/people", new).await
    };
    let good = invite("max@example.com").await;
    assert_eq!((&good["isMailed"], &good["trouble"]), (&json!(true), &Value::Null));
    let mails = fake.take();
    assert!(mails[0].contains(good["link"].as_str().unwrap()), "{mails:?}");
    let bad = invite("gone@example.com").await;
    assert_eq!(bad["isMailed"], json!(false));
    assert!(bad["trouble"].as_str().unwrap().contains("nobody here"), "{bad}");

    // Whoever was here before does not read that they are invited.
    let id = testing::id_of(&db, "Max").await;
    let again = format!("/api/admin/people/{id}/link");
    sam.must("POST", &again, Value::Null).await;
    assert!(fake.take()[0].contains("Sam invites you to Raff"));
    testing::run(&db, "insert into actions (person_id, action) select id, 'login' from people")
        .await;
    sam.must("POST", &again, Value::Null).await;
    assert!(fake.take()[0].contains("A new link to log in to Raff"));

    sam.must("DELETE", path, Value::Null).await;
    assert_eq!(sam.get(path).await.1["server"], Value::Null);
}

#[tokio::test]
async fn everybody_reads_their_own_language() {
    let (_, _, _, db, raff) = three().await;
    let mut browser = Browser::new(&raff);
    browser.language = "de-AT,de;q=0.9,en;q=0.8";
    browser.peer = [203, 0, 113, 9].into();
    let mut log_in = async |password: &str| {
        let who = json!({ "email": "sam@example.com", "password": password });
        browser.send("POST", "/api/login", who).await
    };
    let (_, wrong) = log_in("something else").await;
    assert_eq!(wrong["message"], json!("E-Mail oder Passwort ist falsch."));

    // Emails come in the language of the last login.
    assert_eq!(log_in(PASSWORD).await.0, StatusCode::OK);
    let fake = Fake::start().await;
    assert!(fake.tell(&db).await);
    let [mail] = &fake.take()[..] else { panic!("not one mail") };
    assert!(mail.contains("Neue Anmeldung: Firefox"), "{mail}");
}

#[tokio::test]
async fn news_come_by_mail_if_nobody_saw_them() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let fake = Fake::start().await;
    let id_leo = testing::id_of(&db, "leo").await.to_string();
    let top = ida.top().await;
    ida.upload(&top, &[("a", "a"), ("b", "b"), ("c", "c"), ("d", "d")]).await;
    let share = async |ida: &mut Browser, name: &str| {
        let item = ida.id_in(&top, name).await;
        assert_eq!(ida.give(&item, "person", &id_leo, "view").await, StatusCode::NO_CONTENT);
    };
    share(&mut ida, "a").await;
    share(&mut ida, "b").await;

    // It waits until the mail server is back, and then all of it is one mail.
    fake.is_broken.store(true, Relaxed);
    assert!(!fake.tell(&db).await);
    fake.is_broken.store(false, Relaxed);
    assert!(fake.tell(&db).await);
    let [mail] = &fake.take()[..] else { panic!("not one mail") };
    assert!(mail.contains("leo@example.com") && mail.contains("ida shared 2 files"), "{mail}");
    assert!(fake.tell(&db).await);
    assert_eq!(fake.take().len(), 0, "only once");

    // Not if they saw it already, and not if they do not want it.
    share(&mut ida, "c").await;
    let last = leo.bell().await.1[0]["id"].clone();
    leo.must("POST", "/api/news/seen", json!({ "last": last })).await;
    fake.tell(&db).await;
    assert_eq!(fake.take().len(), 0);
    leo.must("PUT", "/api/news/mails", json!({ "quiet": ["shares"] })).await;
    assert_eq!(leo.get("/api/news/mails").await.1["quiet"], json!(["shares"]));
    share(&mut ida, "d").await;
    fake.tell(&db).await;
    assert_eq!(fake.take().len(), 0);
    leo.must("PUT", "/api/news/mails", json!({ "quiet": [] })).await;

    // An address that takes nothing right now stops nobody else, and gets it later.
    let max = person(&db, "max").await.to_string();
    let d = ida.id_in(&top, "d").await;
    assert_eq!(ida.give(&d, "person", &max, "view").await, StatusCode::NO_CONTENT);
    for set in [
        "update people set email = 'full@example.com' where name = 'leo'",
        "update people set email = 'gone@example.com', mail_after = now() where name = 'leo'",
    ] {
        testing::run(&db, set).await;
        assert!(fake.tell(&db).await);
    }
    let [mail] = &fake.take()[..] else { panic!("not only for max") };
    assert!(mail.contains("max@example.com"), "{mail}");
    assert_eq!(leo.bell().await.0, 1, "it is still in the list");
    testing::run(&db, "update people set email = 'leo@example.com' where name = 'leo'").await;
    fake.tell(&db).await;
    assert_eq!(fake.take().len(), 0, "not yet");
    testing::run(&db, "update people set mail_after = now()").await;
    fake.tell(&db).await;
    assert_eq!(fake.take().len(), 1);
}

/// Somebody can have thousands of them, found one after the other.
#[tokio::test]
async fn many_viruses_are_few_mails() {
    let (mut sam, _, _, db, _) = three().await;
    let fake = Fake::start().await;
    let found = async |name: &str| {
        news::trouble(&db, NewsKind::Virus, json!({ "name": name })).await.unwrap();
        assert!(fake.tell(&db).await);
        fake.take()
    };
    let [mail] = &found("first").await[..] else { panic!("not one mail") };
    assert!(mail.contains("first") && mail.contains("/settings#notifications"), "{mail}");
    assert_eq!(found("second").await.len(), 0, "the 20 minutes are not over");
    testing::run(&db, "update news set mailed_at = mailed_at - interval '20 minutes'").await;
    let [mail] = &found("third").await[..] else { panic!("not one mail") };
    assert!(mail.contains("2 files have a virus"), "{mail}");

    // Without those, an admin still hears about the server.
    sam.must("PUT", "/api/news/mails", json!({ "quiet": ["viruses"] })).await;
    testing::run(&db, "update news set mailed_at = mailed_at - interval '20 minutes'").await;
    assert_eq!(found("fourth").await.len(), 0);
    news::trouble(&db, NewsKind::ScannerGone, json!({})).await.unwrap();
    fake.tell(&db).await;
    let [mail] = &fake.take()[..] else { panic!("not one mail") };
    assert!(mail.contains("The virus scanner does not answer"), "{mail}");
}
