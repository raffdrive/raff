//! Without this, a build with a cache would not notice a new file in `migrations`.

fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
