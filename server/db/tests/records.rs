//! What goes in comes out again.

use std::net::IpAddr;

use raff_db::actions::{self, What, Who};
use raff_db::{people, settings, testing};
use serde_json::json;

#[tokio::test]
async fn actions_and_settings() {
    let db = testing::ready().await;
    let person = people::add(&db, "Sam", "sam@example.com", false).await.unwrap().unwrap();
    for ip in ["203.0.113.7", "2001:db8::7"] {
        let ip: IpAddr = ip.parse().unwrap();
        let who = Who { person: Some(person), session: None, ip: Some(ip) };
        actions::add(&db, who, What::LoginFailed, json!({ "why": "password" })).await.unwrap();
    }
    actions::add(&db, Who::default(), What::Setup, json!({})).await.unwrap();

    let lines = actions::of_person(&db, person).await.unwrap();
    let lines: Vec<_> = lines.iter().map(|l| (l.what.as_str(), l.ip.as_deref())).collect();
    let expected = [("login_failed", Some("2001:db8::7")), ("login_failed", Some("203.0.113.7"))];
    assert_eq!(lines, expected);

    settings::set(&db, "size", 1).await.unwrap();
    settings::set(&db, "size", 2).await.unwrap();
    assert_eq!(settings::get(&db, "size").await.unwrap(), Some(2));
    settings::remove(&db, "size").await.unwrap();
    assert_eq!(settings::get::<i32>(&db, "size").await.unwrap(), None);
}
