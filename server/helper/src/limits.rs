//! What a broken or evil file could do if it took over this process: nothing. It has the one open
//! file it was given, some memory and some seconds.

use std::fs;
use std::path::Path;

use landlock::{
    ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, Scope,
    path_beneath_rules,
};
use rustix::process::{Resource, Rlimit, setpriority_process, setrlimit};

use crate::Result;

const MEGABYTE: u64 = 1024 * 1024;

/// For reading one file: from now on this process, and every one it starts, has nothing but what is
/// open already.
pub fn only_what_is_open(megabytes: u64, seconds: Option<u64>) -> Result<()> {
    set(&[(Resource::Data, megabytes * MEGABYTE), (Resource::Fsize, 0)])?;
    if let Some(seconds) = seconds {
        set(&[(Resource::Cpu, seconds)])?;
    }
    // Programs that came with the system may run, with their libraries: ffmpeg is one.
    // Letters are drawn with the fonts of the system.
    let system =
        ["/usr", "/lib", "/lib64", "/etc/ld.so.cache", "/etc/fonts", "/var/cache/fontconfig"];
    lock(&system.map(Path::new), &[])
}

/// For searching, which goes on for months.
pub fn only_this_folder(folder: &Path, megabytes: u64) -> Result<()> {
    only_these_folders(&[], folder, megabytes)
}

/// It reads some, and writes in one.
pub fn only_these_folders(reads: &[&Path], writes: &Path, megabytes: u64) -> Result<()> {
    set(&[(Resource::Data, megabytes * MEGABYTE)])?;
    lock(reads, &[writes])
}

fn set(limits: &[(Resource, u64)]) -> Result<()> {
    // If the machine has no memory left, this one goes first and not the server. A few old systems
    // do not have it.
    let _ = fs::write("/proc/self/oom_score_adj", "1000");
    for (resource, most) in limits.iter().chain(&[(Resource::Core, 0)]) {
        // One second later it is killed by force. Until then, whoever started it is told why.
        let last = most + u64::from(matches!(resource, Resource::Cpu));
        setrlimit(*resource, Rlimit { current: Some(*most), maximum: Some(last) })?;
    }
    Ok(())
}

/// No other files, no connections (only UDP is left), no signals to others, as far as this Linux
/// knows how to forbid it.
fn lock(reads: &[&Path], writes: &[&Path]) -> Result<()> {
    let all = AccessFs::from_all(ABI::V6) & !AccessFs::Execute;
    Ruleset::default()
        .handle_access(AccessFs::from_all(ABI::V6))?
        .handle_access(AccessNet::from_all(ABI::V6))?
        .scope(Scope::from_all(ABI::V6))?
        .create()?
        .add_rules(path_beneath_rules(reads, AccessFs::from_read(ABI::V6)))?
        .add_rules(path_beneath_rules(writes, all))?
        .restrict_self()?;
    Ok(())
}

/// Whoever opens a folder goes first. But not every other program too: with 19, the last place, a
/// server that is busy with something else read half as many files. It counts for this thread and all
/// that it starts.
pub fn not_in_a_hurry() -> Result<()> {
    Ok(setpriority_process(None, 10)?)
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
        only_what_is_open(100, Some(20)).unwrap();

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
