//! Uses Raff like a browser does, with a real Postgres behind it.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "a test may fail")]

mod activity;
mod apps;
mod browser;
mod bundles;
mod changes;
mod cleaning;
mod codes;
mod compare;
mod description;
mod devices;
mod doors;
mod downloads;
mod edits;
mod export;
mod fake_sso;
mod films;
mod folders;
mod import;
mod links;
mod lists;
mod login;
mod looking;
mod moving;
mod only_sso;
mod passkeys;
mod people;
mod scanning;
mod sharing;
mod sso;
mod storage;
mod tags;
mod trash;
mod tree;
mod uploads;
mod zips;
