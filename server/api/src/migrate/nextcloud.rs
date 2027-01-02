//! Nextcloud knows nearly everything only in its database, which can be one of four kinds. So a small
//! program runs inside Nextcloud, [`SCRIPT`], and writes it down as JSON.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use raff_db::access::Level;
use serde::Deserialize;
use time::OffsetDateTime;

use super::{
    Cloud, Group, Left, OldLink, Part, Person, Place, Share, Space, Version, Versions, Who, walk,
};

pub const SCRIPT: &str = include_str!("nextcloud.php");

/// The numbers that Nextcloud adds up for what somebody may do.
const READ: u32 = 1;
const CHANGE: u32 = 2;
const ADD_AND_DELETE: u32 = 4 + 8;
const SHARE: u32 = 16;

/// What the script writes. Every place is a path in the data folder, or nothing if it is not in there.
#[derive(Deserialize)]
struct Known {
    people: Vec<Somebody>,
    groups: Vec<Members>,
    drives: Vec<TeamFolder>,
    shares: Vec<Shared>,
    stars: Vec<Star>,
    tags: Vec<Tag>,
    rules: Vec<Option<String>>,
    locked: Vec<Option<String>>,
    /// Whose files are there, although Nextcloud does not know them.
    strangers: Vec<String>,
    /// Folders that are not in Nextcloud itself, such as a network drive.
    external: Vec<String>,
    are_links_off: bool,
    versions: Vec<Old>,
}

#[derive(Deserialize)]
struct Somebody {
    id: String,
    name: String,
    email: Option<String>,
    is_off: bool,
    is_guest: bool,
    home: Option<PathBuf>,
    /// There are files, but not in the data folder.
    is_elsewhere: bool,
}

#[derive(Deserialize)]
struct Members {
    id: String,
    name: String,
    people: Vec<String>,
}

#[derive(Deserialize)]
struct TeamFolder {
    name: String,
    folder: Option<PathBuf>,
    members: Vec<Member>,
}

#[derive(Deserialize)]
struct Member {
    r#type: String,
    id: String,
    permissions: u32,
    manages: bool,
}

#[derive(Deserialize)]
struct Shared {
    r#type: u32,
    with: Option<String>,
    at: Option<String>,
    /// What the other one sees.
    name: String,
    owner: String,
    /// It does not open in Nextcloud any more.
    is_dead: bool,
    permissions: u32,
    until: Option<i64>,
    no_download: bool,
    token: Option<String>,
    password: Option<String>,
}

#[derive(Deserialize)]
struct Star {
    person: String,
    at: Option<String>,
}

#[derive(Deserialize)]
struct Tag {
    name: String,
    at: Option<String>,
}

#[derive(Deserialize)]
struct Old {
    of: Option<String>,
    file: Option<PathBuf>,
    changed_at: i64,
}

/// `data` is the folder with the files, `known` what the script wrote.
pub fn read(data: &Path, known: &str) -> Result<Cloud, String> {
    let known: Known = serde_json::from_str(known)
        .map_err(|e| format!("this is not what `raff migrate script` writes: {e}"))?;
    let mut spaces = Vec::new();
    let mut left = Vec::new();
    // Who is in which group, to see who can open a team folder.
    let in_group: HashSet<_> = known
        .groups
        .iter()
        .flat_map(|group| group.people.iter().map(|person| (group.id.clone(), person.clone())))
        .collect();
    let mut can_open = HashMap::new();
    for person in &known.people {
        if let Some(home) = &person.home {
            let folder = data.join(home).join("files");
            let owner = Some(person.id.clone());
            spaces.push(Space { folder, owner, name: person.id.clone(), members: vec![] });
        }
        if person.is_elsewhere {
            let why = "these files are not in the data folder. Copy them with rclone";
            let why = format!("{}, with all files: {why}", person.id);
            left.push(Left { part: None, space: None, why });
        }
    }
    for name in known.strangers {
        let why = "Nextcloud does not know this person. If people come from LDAP: does it answer?";
        let why = format!("{name}, with all files: {why}");
        left.push(Left { part: None, space: None, why });
    }
    for folder in known.external {
        let why = format!("{folder}: an external storage, so its files are not in Nextcloud");
        left.push(Left { part: None, space: None, why });
    }
    for drive in known.drives {
        let (name, Some(folder)) = (drive.name, drive.folder) else { continue };
        let (managers, members): (Vec<_>, Vec<_>) =
            drive.members.into_iter().partition(|member| member.manages);
        let about = members.iter().map(|it| (it.r#type.clone(), it.id.clone(), it.permissions));
        can_open.insert(data.join(&folder), about.collect::<Vec<_>>());
        let mut all = Vec::new();
        for member in members {
            let Some(who) = who(&member.r#type, member.id) else {
                let why =
                    format!("{name}: a team of Nextcloud could open it. Raff has only groups");
                left.push(Left { part: Some(Part::SharedDrives), space: None, why });
                continue;
            };
            // Whoever manages it here could only do that if they could open it.
            let manages = managers
                .iter()
                .any(|it| self::who(&it.r#type, it.id.clone()).as_ref() == Some(&who));
            let level = level(member.permissions, true);
            if level != Some(Level::Edit) && member.permissions & (CHANGE | ADD_AND_DELETE) != 0 {
                let now = if level.is_some() { "only look" } else { "not open it" };
                let why = format!("{name}: others could change a part of it. Now they can {now}");
                left.push(Left { part: Some(Part::SharedDrives), space: None, why });
            }
            if let Some(level) = level {
                let can_manage = manages && level == Level::Edit && member.permissions & SHARE != 0;
                all.push((who, if can_manage { Level::Manage } else { level }));
            }
        }
        spaces.push(Space { folder: data.join(folder), owner: None, name, members: all });
    }
    let (spaces, missing): (Vec<_>, Vec<_>) =
        spaces.into_iter().partition(|space| space.folder.is_dir());
    if let (true, Some(space)) = (spaces.is_empty(), missing.first()) {
        return Err(format!(
            "{:?} is not there. Is this the data folder? And may Raff read it?",
            space.folder
        ));
    }
    left.extend(missing.into_iter().map(|Space { name, folder, .. }| {
        let why = format!("{name}, with all files: the folder {folder:?} is not there");
        Left { part: None, space: None, why }
    }));

    let folders: HashMap<_, _> =
        spaces.iter().enumerate().map(|(at, space)| (space.folder.as_path(), at)).collect();
    let place = |at: Option<&String>| {
        let at = data.join(at?);
        let (top, space) = at.ancestors().find_map(|it| Some((it, *folders.get(it)?)))?;
        Some(Place { space, path: at.strip_prefix(top).ok()?.to_str()?.to_owned() })
    };
    // May this person still do that in the team folder? In the files of a person: always.
    let may = |space: &Space, person: &str, right: u32| {
        can_open.get(&space.folder).is_none_or(|members| {
            members.iter().any(|(kind, id, rights)| {
                let is_in = kind == "team" || in_group.contains(&(id.clone(), person.to_owned()));
                is_in && rights & right == right
            })
        })
    };
    let (mut shares, mut links) = (Vec::new(), Vec::new());
    if known.are_links_off {
        let why = "Public links: they are switched off in Nextcloud, so none of them came".into();
        left.push(Left { part: Some(Part::Links), space: None, why });
    }
    for share in known.shares {
        let is_link = matches!(share.r#type, 3 | 4);
        if is_link && known.are_links_off {
            continue;
        }
        let part = if is_link { Part::Links } else { Part::Shares };
        let at = place(share.at.as_ref());
        let what = match at.as_ref().and_then(|at| Some((spaces.get(at.space)?, at))) {
            Some((space, at)) => space.says(&at.path),
            None => format!("{}: {}", share.owner, share.name.trim_start_matches('/')),
        };
        let mut no = |why: &str| {
            let space = at.as_ref().map(|at| at.space);
            left.push(Left { part: Some(part), space, why: format!("{what}: {why}") });
        };
        let until = share.until.and_then(|until| OffsetDateTime::from_unix_timestamp(until).ok());
        if until.is_some_and(|until| until < OffsetDateTime::now_utc()) {
            continue; // over, also in Nextcloud
        }
        let Some(at) = at.clone() else {
            no("shared, but not in the files of a person or a team folder");
            continue;
        };
        // A link needs the right to share for ever, and a share only once.
        let needed = if is_link { READ | SHARE } else { READ };
        let is_gone = |space: &Space| !may(space, &share.owner, needed);
        let is_dead = share.is_dead || spaces.get(at.space).is_some_and(is_gone);
        let can = level(share.permissions, share_is_folder(data, share.at.as_ref()));
        let Some(can) = can else {
            no("others could add files there without seeing them. Raff has nothing like that");
            continue;
        };
        if share.no_download {
            no("shared without the right to download. Raff cannot promise that");
            continue;
        }
        let can_change = share.permissions & (CHANGE | ADD_AND_DELETE) != 0;
        if is_link {
            let Some(token) = share.token else { continue };
            if can_change && !is_dead {
                no(
                    "whoever has the link could also change something. Now they can only look and download",
                );
            }
            // "3|$argon2id$..." says which way of Nextcloud it is.
            let hash = share.password.map(|hash| match hash.split_once('|') {
                Some((_, hash)) => hash.to_owned(),
                None => hash,
            });
            links.push(OldLink { at, token, password_hash: hash, expires_at: until, is_dead });
            continue;
        }
        let with = share.with.unwrap_or_default();
        let with = match share.r#type {
            0 => Who::Person(with),
            1 => Who::Group(with),
            6 | 9 => {
                no(&format!("shared with {with} on another server. Raff has nothing like that"));
                continue;
            }
            7 => {
                no("shared with a team of Nextcloud. Raff has only groups");
                continue;
            }
            10 => {
                no("shared in a conversation of Talk");
                continue;
            }
            _ => {
                no("shared in a way that Raff does not know");
                continue;
            }
        };
        if until.is_some() {
            no("shared only until some day. In Raff only links have an end");
            continue;
        }
        if can == Level::View && can_change && !is_dead {
            no("others could change a part of it. Now they can only look");
        }
        shares.push(Share { at, with, level: can, is_dead });
    }
    for at in known.locked.iter().filter_map(|at| place(at.as_ref())) {
        let Some(space) = spaces.get(at.space) else { continue };
        let why = "only the apps of Nextcloud can read what is in there (end-to-end encryption). It comes as it is, and nobody can open it. Move it with one of these apps";
        let why = format!("{}: {why}", space.says(&at.path));
        left.push(Left { part: None, space: Some(at.space), why });
    }

    let (all_stars, all_tags) = (known.stars.len(), known.tags.len());
    let stars = known.stars.into_iter();
    let stars: Vec<_> =
        stars.filter_map(|star| Some((star.person, place(star.at.as_ref())?))).collect();
    let tags = known.tags.into_iter();
    let tags: Vec<_> = tags.filter_map(|tag| Some((tag.name, place(tag.at.as_ref())?))).collect();
    for (part, count) in
        [(Part::Starred, all_stars - stars.len()), (Part::Tags, all_tags - tags.len())]
    {
        if count > 0 {
            let why = "on files in the bin or in an external storage";
            let why = format!("{}: {count} {why}", part.word());
            left.push(Left { part: Some(part), space: None, why });
        }
    }
    let rules = known.rules.iter().filter_map(|at| place(at.as_ref())).collect();
    let of_teams: Vec<_> = known
        .versions
        .into_iter()
        .filter_map(|old| {
            let changed_at = OffsetDateTime::from_unix_timestamp(old.changed_at).ok()?;
            Some((place(old.of.as_ref())?, data.join(old.file?), changed_at))
        })
        .collect();
    let homes: Vec<_> = spaces
        .iter()
        .map(|space| {
            space.owner.as_ref().and(space.folder.parent()).map(|home| home.join("files_versions"))
        })
        .collect();
    let versions = move |space: usize, is_wanted: bool| {
        let mut all = match homes.get(space) {
            Some(Some(folder)) => versions(folder),
            _ => {
                let here = of_teams.iter().filter(|(at, ..)| at.space == space);
                let here = here.map(|(at, file, changed_at)| Version {
                    path: at.path.clone(),
                    file: file.clone(),
                    changed_at: *changed_at,
                });
                Versions { found: here.collect(), ..Versions::default() }
            }
        };
        if !is_wanted {
            return all; // to look into each would take long
        }
        // Nextcloud decrypts only the files themselves.
        let encrypted = all.found.extract_if(.., |version| is_encrypted(&version.file));
        let why = |version: Version| format!("{}: Nextcloud encrypted it", version.file.display());
        all.missing.extend(encrypted.map(why));
        all
    };

    let people = known.people.into_iter().map(|person| Person {
        login: person.id.clone(),
        id: person.id,
        name: person.name,
        email: person.email,
        is_off: person.is_off,
        is_guest: person.is_guest,
    });
    let groups = known.groups.into_iter().filter(|group| !group.people.is_empty());
    let groups = groups.map(|Members { id, name, people }| Group { id, name, people });
    Ok(Cloud {
        people: people.collect(),
        groups: groups.collect(),
        spaces,
        shares,
        links,
        stars,
        tags,
        rules,
        left,
        versions: Box::new(versions),
    })
}

fn who(kind: &str, id: String) -> Option<Who> {
    match kind {
        "user" => Some(Who::Person(id)),
        "group" => Some(Who::Group(id)),
        _ => None,
    }
}

fn share_is_folder(data: &Path, at: Option<&String>) -> bool {
    at.is_some_and(|at| data.join(at).is_dir())
}

/// Never more than they could do there. Nothing if they could not even look.
fn level(permissions: u32, is_folder: bool) -> Option<Level> {
    let needed = if is_folder { CHANGE | ADD_AND_DELETE } else { CHANGE };
    let level = if permissions & needed == needed { Level::Edit } else { Level::View };
    (permissions & READ != 0).then_some(level)
}

fn is_encrypted(file: &Path) -> bool {
    let mut start = [0; 7];
    let read = File::open(file).and_then(|mut file| file.read_exact(&mut start));
    read.is_ok() && start == *b"HBEGIN:"
}

/// `Trip/plan.txt.v1700086400` is how `Trip/plan.txt` was at that second.
fn versions(folder: &Path) -> Versions {
    let (files, missing) = walk(folder);
    let version = |file: PathBuf| {
        let path = file.strip_prefix(folder).ok()?.to_str()?;
        let (path, date) = path.rsplit_once(".v")?;
        let changed_at = OffsetDateTime::from_unix_timestamp(date.parse().ok()?).ok()?;
        Some(Version { path: path.into(), changed_at, file })
    };
    Versions { found: files.into_iter().filter_map(version).collect(), missing, hidden: 0 }
}
