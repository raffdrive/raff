//! The server: web addresses and nothing else. No SQL, and it never looks inside a file.

fn main() {
    println!("Raff {}", env!("CARGO_PKG_VERSION"));
}
