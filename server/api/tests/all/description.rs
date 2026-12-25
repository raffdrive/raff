use std::{env, fs};

/// The website's code for the API is made from this file, so it has to be up to date.
#[test]
fn the_description_of_the_api_is_up_to_date() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/openapi.json");
    let api = axkit::openapi("Raff", env!("CARGO_PKG_VERSION"));
    let api = format!("{api:#}\n");
    if env::var_os("UPDATE").is_some() {
        fs::write(file, &api).unwrap();
    }
    assert!(fs::read_to_string(file).unwrap() == api, "run `./check update`");
}
