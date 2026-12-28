//! What a photo knows about itself, from the real program.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

use std::fs::File;
use std::path::PathBuf;
use std::process::Command;

use serde_json::{Value, json};

fn about(name: &str) -> Option<Value> {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/files").join(name);
    let mut helper = Command::new(env!("CARGO_BIN_EXE_raff-helper"));
    let answer = helper.args(["about", "100"]).stdin(File::open(file).unwrap()).output().unwrap();
    answer.status.success().then(|| serde_json::from_slice(&answer.stdout).unwrap())
}

#[test]
fn a_photo_says_when_and_where() {
    let photo = about("place.jpg").unwrap();
    // The phone was held upright.
    assert_eq!((&photo["width"], &photo["height"]), (&json!(40), &json!(60)));
    assert_eq!(photo["takenAt"], "2026-05-06T07:08:09");
    assert_eq!((&photo["camera"], &photo["iso"]), (&json!("Google Pixel 9"), &json!(50)));
    assert_eq!((&photo["aperture"], &photo["focalLength"]), (&json!(1.7), &json!(25)));
    assert!((photo["exposure"].as_f64().unwrap() - 1.0 / 120.0).abs() < 1e-6);
    let place = &photo["place"];
    assert!((place["latitude"].as_f64().unwrap() - 21.4225).abs() < 1e-4);
    assert!((place["longitude"].as_f64().unwrap() - 39.8262).abs() < 1e-4);
    assert_eq!(
        (&place["town"]["name"], &place["town"]["country"]),
        (&json!("Makkah"), &json!("SA"))
    );

    let phone = about("phone.heic").unwrap();
    assert_eq!(phone["place"], Value::Null);
    assert_eq!(about("letter.pdf"), None);
}
