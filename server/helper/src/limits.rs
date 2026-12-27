//! What a broken or evil file could do if it took over this process: nothing. It has the one open
//! file it was given, some memory and some seconds.

use std::fs;

use landlock::{
    ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, Scope,
    path_beneath_rules,
};
use rustix::process::{Resource, Rlimit, setpriority_process, setrlimit};

use crate::Result;

const MEGABYTE: u64 = 1024 * 1024;
/// Of work, not of waiting.
const MOST_SECONDS: u64 = 20;

/// From now on this process, and every one it starts, has nothing but what is open already.
pub fn only_what_is_open(megabytes: u64) -> Result<()> {
    // If the machine has no memory left, this one goes first and not the server. A few old systems
    // do not have it.
    let _ = fs::write("/proc/self/oom_score_adj", "1000");
    setpriority_process(None, 19)?; // whoever opens a folder goes first
    let limits = [
        (Resource::Data, megabytes * MEGABYTE),
        (Resource::Cpu, MOST_SECONDS),
        (Resource::Fsize, 0),
        (Resource::Core, 0),
    ];
    for (resource, most) in limits {
        setrlimit(resource, Rlimit { current: Some(most), maximum: Some(most) })?;
    }
    // No files, no network, no signals to others, as far as this Linux knows how to forbid it.
    // Programs that came with the system may run, with their libraries: ffmpeg is one.
    let abi = ABI::V6;
    let programs = ["/usr", "/lib", "/lib64", "/etc/ld.so.cache"];
    let programs = path_beneath_rules(programs, AccessFs::from_read(abi));
    Ruleset::default()
        .handle_access(AccessFs::from_all(abi))?
        .handle_access(AccessNet::from_all(abi))?
        .scope(Scope::from_all(abi))?
        .create()?
        .add_rules(programs)?
        .restrict_self()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::process::Command;

    use super::*;

    /// Every test is a process of its own, so this locks up nobody else.
    #[test]
    fn nothing_else_can_be_reached() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        only_what_is_open(100).unwrap();

        assert!(fs::read("/proc/self/environ").is_err());
        assert!(fs::read("/etc/hostname").is_err());
        assert!(fs::read_dir(env!("CARGO_MANIFEST_DIR")).is_err());
        assert!(fs::write("/tmp/raff-helper-was-here", "").is_err());
        assert!(std::net::TcpStream::connect(listener.local_addr().unwrap()).is_err());
        let parent = std::os::unix::process::parent_id().to_string();
        assert!(!Command::new("/usr/bin/kill").args(["-0", &parent]).status().unwrap().success());
        assert!(Vec::<u8>::new().try_reserve_exact(200 * 1024 * 1024).is_err());
        assert!(Vec::<u8>::new().try_reserve_exact(50 * 1024 * 1024).is_ok());
    }
}
