//! OpenCloud writes what it knows about a file onto the file itself, as attributes. Only names and
//! emails are not there. Its API says them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use raff_db::access::Level;
use serde::Deserialize;
use serde_bytes::ByteBuf;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use walkdir::{DirEntry, WalkDir};

use super::{
    Cloud, Group, Left, OldLink, Part, Person, Place, Share, Space, Version, Versions, Who, walk,
};
use crate::import::OF_OPENCLOUD;

/// Next to the files of every space: their older versions, and attributes that got too long.
const NODES: &str = ".oc-nodes";

/// People and groups, as the API answers.
#[derive(Deserialize)]
struct Answer {
    value: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    #[serde(default)]
    display_name: String,
    mail: Option<String>,
    /// What people type to log in.
    on_premises_sam_account_name: Option<String>,
    account_enabled: Option<bool>,
    #[serde(default)]
    members: Vec<Member>,
}

#[derive(Deserialize)]
struct Member {
    id: String,
}

/// A public link, in `publicshares.json`. There it is text inside the text.
#[derive(Deserialize)]
struct Locked {
    #[serde(default)]
    password: String,
    share: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PublicLink {
    token: String,
    resource_id: Resource,
    permissions: Permissions,
    expiration: Option<Seconds>,
    mtime: Option<Seconds>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Resource {
    opaque_id: String,
}

#[derive(Deserialize)]
struct Permissions {
    #[serde(default)]
    permissions: Rights,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Rights {
    initiate_file_download: bool,
    initiate_file_upload: bool,
}

#[derive(Deserialize)]
struct Seconds {
    seconds: String,
}

impl Seconds {
    fn date(&self) -> Option<OffsetDateTime> {
        OffsetDateTime::from_unix_timestamp(self.seconds.parse().ok()?).ok()
    }
}

/// `data` is the folder of OpenCloud, usually `/var/lib/opencloud`. `known` is what the API says about
/// people, and after that what it says about groups.
pub fn read(data: &Path, known: &str) -> Result<Cloud, String> {
    let mut answers = serde_json::Deserializer::from_str(known).into_iter::<Answer>();
    let mut answer = || answers.next()?.ok().map(|answer| answer.value);
    let (Some(people), Some(groups)) = (answer(), answer()) else {
        return Err("this is not what OpenCloud says about its people and groups. Look into the file: most of the time it says what went wrong".into());
    };
    let people = people.into_iter().map(|person| Person {
        login: person.on_premises_sam_account_name.unwrap_or_else(|| person.id.clone()),
        id: person.id,
        name: person.display_name,
        email: person.mail.filter(|mail| !mail.is_empty()),
        is_off: person.account_enabled == Some(false),
        is_guest: false,
    });
    let groups = groups.into_iter().filter(|group| !group.members.is_empty());
    let groups = groups.map(|group| Group {
        id: group.id,
        name: group.display_name,
        people: group.members.into_iter().map(|member| member.id).collect(),
    });
    let mut cloud = Cloud {
        people: people.collect(),
        groups: groups.collect(),
        spaces: vec![],
        shares: vec![],
        links: vec![],
        stars: vec![],
        tags: vec![],
        rules: vec![],
        left: vec![],
        versions: Box::new(|_, _| Versions::default()),
    };
    let files = data.join("storage/users");
    let all = WalkDir::new(&files).max_depth(4).sort_by_file_name().into_iter();
    let all = all.filter_entry(|entry| !entry.file_name().as_encoded_bytes().starts_with(b"."));
    let nothing = || {
        format!(
            "no files of people in {files:?}. Either this is not the folder of OpenCloud, or it does not keep them as normal files (STORAGE_USERS_DRIVER is not posix). Then move them with rclone instead"
        )
    };
    if !files.is_dir() {
        return Err(nothing());
    }
    for entry in all {
        let folder = entry.map_err(|e| e.to_string())?.into_path();
        if folder.join(NODES).is_dir() {
            cloud.space(folder)?;
        }
    }
    if cloud.spaces.is_empty() {
        return Err(nothing());
    }
    let links = public_links(&data.join("storage/metadata")).unwrap_or_else(|why| {
        let why = format!("Public links: none of them came. {why}");
        cloud.left.push(Left { part: Some(Part::Links), space: None, why });
        vec![]
    });
    let with_link: HashSet<_> =
        links.iter().map(|(link, _)| link.resource_id.opaque_id.clone()).collect();
    let (mut ids, mut hidden) = (HashMap::new(), HashSet::new());
    for at in 0..cloud.spaces.len() {
        cloud.attributes(at, &with_link, &mut ids, &mut hidden);
    }
    for (link, hash) in links {
        cloud.link(link, hash, &ids);
    }
    let folders: Vec<_> = cloud.spaces.iter().map(|space| space.folder.clone()).collect();
    cloud.versions = Box::new(move |space, _| {
        let mut all = folders.get(space).map(|it| versions(it)).unwrap_or_default();
        let is_hidden = |version: &mut Version| {
            let mut above = Path::new(&version.path).ancestors();
            above.any(|it| it.to_str().is_some_and(|it| hidden.contains(&(space, it.to_owned()))))
        };
        all.hidden = all.found.extract_if(.., is_hidden).count();
        all
    });
    Ok(cloud)
}

impl Cloud {
    fn space(&mut self, folder: PathBuf) -> Result<(), String> {
        let about = attributes(&folder, &folder)?;
        let text =
            |name: &str| about.get(name).and_then(|it| str::from_utf8(it).ok()).map(str::to_owned);
        let name = text("space.name").unwrap_or_default();
        let owner = match text("space.type").as_deref() {
            Some("personal") => Some(text("owner.id").unwrap_or_default()),
            Some("project") => None,
            _ => return Ok(()),
        };
        if about.contains_key("dtime") {
            let why = format!("{name}: this space is switched off there");
            self.left.push(Left { part: None, space: None, why });
            return Ok(());
        }
        let known = |id: &String| self.people.iter().find(|person| person.id == *id);
        let name = match &owner {
            Some(id) if let Some(person) = known(id) => person.login.clone(),
            Some(_) => {
                let why =
                    format!("{name}, with all files: OpenCloud does not know this person any more");
                self.left.push(Left { part: None, space: None, why });
                return Ok(());
            }
            None => name,
        };
        self.spaces.push(Space { folder, owner, name, members: vec![] });
        Ok(())
    }

    /// Goes through all files of a space and reads what is written on them: who may open them, tags,
    /// and who starred them. Also notes where the files with a link are.
    fn attributes(
        &mut self,
        at: usize,
        with_link: &HashSet<String>,
        ids: &mut HashMap<String, Place>,
        hidden: &mut HashSet<(usize, String)>,
    ) {
        let Some(top) = self.spaces.get(at).map(|space| space.folder.clone()) else { return };
        for (file, path) in files(&top) {
            let place = Place { space: at, path };
            let file = match file {
                Ok(file) => file,
                Err(why) => {
                    self.left.push(Left { part: None, space: Some(at), why });
                    self.rules.push(place);
                    continue;
                }
            };
            let about = match attributes(&top, &file) {
                Ok(about) => about,
                Err(_) if !file.exists() => continue, // somebody deleted it just now
                Err(why) => {
                    // Perhaps it is closed for somebody.
                    self.left.push(Left { part: None, space: Some(at), why });
                    self.rules.push(place);
                    continue;
                }
            };
            for (name, value) in about {
                let value = str::from_utf8(&value).unwrap_or_default();
                if name == "id" && with_link.contains(value) {
                    ids.insert(value.into(), place.clone());
                } else if name == "md.tags" {
                    let tags = value.split(',').filter(|tag| !tag.is_empty());
                    self.tags.extend(tags.map(|tag| (tag.to_owned(), place.clone())));
                } else if let Some(person) = name.strip_prefix("fav.") {
                    self.stars.push((person.into(), place.clone()));
                } else if let Some(who) = name.strip_prefix("grant.")
                    && !self.grant(&place, who, value, file.is_dir())
                {
                    hidden.insert((at, place.path.clone()));
                }
            }
        }
    }

    /// Somebody may open this. `who` is such as `u:<id>`, and `grant` such as
    /// `t=A:f=:p=txrwaduUq:c=<who did it>:e=<end>`. False if they may not see older versions, which
    /// everybody in Raff may who can open the file.
    fn grant(&mut self, at: &Place, who: &str, grant: &str, is_folder: bool) -> bool {
        let Some(space) = self.spaces.get_mut(at.space) else { return true };
        let fields =
            grant.trim_matches(['\0', '\n']).split(':').filter_map(|it| it.split_once('='));
        let fields: HashMap<_, _> = fields.collect();
        let field = |name| fields.get(name).copied().unwrap_or_default();
        let can = |letters: &str| letters.chars().all(|letter| field("p").contains(letter));
        let what = space.says(&at.path);
        let (is_drive, is_top) = (space.owner.is_none(), at.path.is_empty());
        let part = if is_drive && is_top { Part::SharedDrives } else { Part::Shares };
        let mut no = |why: &str| {
            let why = format!("{what}: {why}");
            self.left.push(Left { part: Some(part), space: Some(at.space), why });
            true
        };
        let with = match who.split_once(':') {
            Some(("u", id)) => Who::Person(id.into()),
            Some(("g", id)) => Who::Group(id.into()),
            _ => return no("shared with a guest who has no account"),
        };
        if space.owner.as_deref().is_some_and(|owner| with == Who::Person(owner.into())) {
            return true;
        }
        if field("t") != "A" || field("p").is_empty() {
            self.rules.push(at.clone());
            return true;
        }
        let until: i128 = field("e").parse().unwrap_or_default();
        if until != 0 {
            if OffsetDateTime::from_unix_timestamp_nanos(until)
                .is_ok_and(|it| it > OffsetDateTime::now_utc())
            {
                no("shared only until some day. In Raff only links have an end");
            }
            return true;
        }
        let level = match can("r") {
            false if !can("w") && !can("a") => {
                return no("shared without the right to download. Raff cannot promise that");
            }
            false => {
                return no(
                    "others could add files there without seeing them. Raff has nothing like that",
                );
            }
            true if can(if is_folder { "wadC" } else { "wC" }) => Level::Manage,
            true if can(if is_folder { "wad" } else { "w" }) => Level::Edit,
            true => Level::View,
        };
        if level == Level::View && (can("w") || can("a") || can("d")) {
            no("others could change a part of it. Now they can only look");
        }
        if part == Part::SharedDrives {
            space.members.push((with, level));
        } else {
            self.shares.push(Share { at: at.clone(), with, level, is_dead: false });
        }
        can("v")
    }

    fn link(
        &mut self,
        link: PublicLink,
        password_hash: Option<String>,
        ids: &HashMap<String, Place>,
    ) {
        let expires_at = link.expiration.as_ref().and_then(Seconds::date);
        if expires_at.is_some_and(|end| end < OffsetDateTime::now_utc()) {
            return;
        }
        // Without a place the file is gone, and nobody can open the link there either.
        let Some(at) = ids.get(&link.resource_id.opaque_id) else { return };
        let Some(space) = self.spaces.get(at.space) else { return };
        let Rights { initiate_file_download, initiate_file_upload } = link.permissions.permissions;
        let why = match (initiate_file_download, initiate_file_upload) {
            (true, false) => None,
            (true, true) => Some(
                "whoever has the link could also change something. Now they can only look and download",
            ),
            (false, true) => {
                Some("others could add files there without seeing them. Raff has nothing like that")
            }
            (false, false) => {
                Some("its link is only for people with an account. Share it with them")
            }
        };
        if let Some(why) = why {
            let why = format!("{}: {why}", space.says(&at.path));
            self.left.push(Left { part: Some(Part::Links), space: Some(at.space), why });
        }
        if initiate_file_download {
            let (at, token) = (at.clone(), link.token);
            self.links.push(OldLink { at, token, password_hash, expires_at, is_dead: false });
        }
    }
}

/// The space itself and everything in it that people see, each with its path in the space. If it
/// cannot be read: why.
fn files(top: &Path) -> impl Iterator<Item = (Result<PathBuf, String>, String)> + use<'_> {
    let all = WalkDir::new(top).sort_by_file_name().into_iter();
    let is_theirs = |name: &OsStr| OF_OPENCLOUD.iter().any(|it| name == *it);
    let all = all.filter_entry(move |it| it.depth() != 1 || !is_theirs(it.file_name()));
    all.filter_map(move |entry| {
        let file = match &entry {
            Ok(it) if !(it.file_type().is_file() || it.file_type().is_dir()) => return None,
            Ok(it) => it.path(),
            Err(error) => error.path().filter(|it| it.exists())?, // or somebody deleted it just now
        };
        let path = file.strip_prefix(top).ok()?.to_string_lossy().into_owned();
        Some((entry.map(DirEntry::into_path).map_err(|e| e.to_string()), path))
    })
}

/// What OpenCloud wrote onto a file, without the `user.oc.` in front.
fn attributes(top: &Path, file: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let wrong = |e: &dyn std::fmt::Display| format!("cannot read what is written on {file:?}: {e}");
    let mut all = BTreeMap::new();
    for name in xattr::list(file).map_err(|e| wrong(&e))? {
        if let Some(short) = name.to_str().and_then(|name| name.strip_prefix("user.oc.")) {
            let value = xattr::get(file, &name).map_err(|e| wrong(&e))?;
            all.insert(short.to_owned(), value.unwrap_or_default());
        }
    }
    // If too many people may open it, they are in a file of their own.
    if all.get("metadata_offloaded").is_some_and(|it| it == b"1") {
        let id = all.get("id").and_then(|id| str::from_utf8(id).ok()).unwrap_or_default();
        all.extend(packed(&top.join(NODES).join(spread(id) + ".mpk")).map_err(|e| wrong(&e))?);
    }
    Ok(all)
}

/// The same attributes in a file.
fn packed(file: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    let all: BTreeMap<String, ByteBuf> =
        rmp_serde::from_slice(&bytes).map_err(|e| e.to_string())?;
    let all = all.into_iter().filter_map(|(name, value)| {
        Some((name.strip_prefix("user.oc.")?.to_owned(), value.into_vec()))
    });
    Ok(all.collect())
}

/// `abcdefgh-1` is at `ab/cd/ef/gh/-1`, so no folder gets too big.
fn spread(id: &str) -> String {
    match id.split_at_checked(8) {
        Some((start, rest)) => {
            let parts = start.as_bytes().chunks(2).map(String::from_utf8_lossy);
            parts.collect::<Vec<_>>().join("/") + "/" + rest
        }
        None => id.into(),
    }
}

/// All public links with their locked password, the oldest first. They are in a file that OpenCloud
/// keeps in a cloud of its own.
fn public_links(data: &Path) -> Result<Vec<(PublicLink, Option<String>)>, String> {
    let (all, mut problems) = walk(data);
    let is_node = |file: &PathBuf| {
        let name = file.file_name().and_then(OsStr::to_str).unwrap_or_default();
        name.ends_with(".mpk")
            && !name.contains(".REV.")
            && file.components().any(|it| it.as_os_str() == "nodes")
    };
    for file in all.into_iter().filter(is_node) {
        let about = match packed(&file) {
            Ok(about) => about,
            Err(error) => {
                problems.push(format!("{}: {error}", file.display()));
                continue;
            }
        };
        if about.get("name").is_none_or(|name| name != b"publicshares.json") {
            continue;
        }
        let blob = about.get("blobid").and_then(|id| str::from_utf8(id).ok()).unwrap_or_default();
        let space = file.ancestors().find(|it| it.file_name().is_some_and(|name| name == "nodes"));
        let blob = space.and_then(Path::parent).unwrap_or(data).join("blobs").join(spread(blob));
        let wrong =
            |e: &dyn std::fmt::Display| format!("cannot read the public links in {blob:?}: {e}");
        let text = fs::read(&blob).map_err(|e| wrong(&e))?;
        let all: BTreeMap<String, Locked> = serde_json::from_slice(&text).map_err(|e| wrong(&e))?;
        let links = all.into_values().map(|Locked { share, password }| {
            let link: PublicLink = serde_json::from_str(&share).map_err(|e| wrong(&e))?;
            Ok((link, Some(password).filter(|it| !it.is_empty())))
        });
        let mut links = links.collect::<Result<Vec<_>, String>>()?;
        links.sort_by_key(|(link, _)| link.mtime.as_ref().and_then(Seconds::date));
        return Ok(links);
    }
    Err(problems.into_iter().next().unwrap_or(format!("There is no publicshares.json in {data:?}")))
}

/// `.oc-nodes/af/fd/b5/4e/-the-rest.REV.2023-11-15T22:13:20Z` is how the file with this ID was then.
fn versions(top: &Path) -> Versions {
    let nodes = top.join(NODES);
    let (old, missing) = walk(&nodes);
    let old = old.into_iter().filter_map(|file| {
        let name = file.strip_prefix(&nodes).ok()?.to_str()?.replace('/', "");
        let (id, date) = name.split_once(".REV.")?;
        // The program changed the file at this time, or a bit later than somebody saved it.
        let changed_at = OffsetDateTime::parse(date, &Rfc3339).ok()?;
        Some((id.to_owned(), file, changed_at))
    });
    let old: Vec<_> = old.collect();
    if old.is_empty() {
        return Versions { missing, ..Versions::default() };
    }
    let paths: HashMap<_, _> = files(top)
        .filter_map(|(file, path)| {
            let id = xattr::get(file.ok()?, "user.oc.id").ok()??;
            Some((String::from_utf8(id).ok()?, path))
        })
        .collect();
    let old = old.into_iter().filter_map(|(id, file, changed_at)| {
        Some(Version { path: paths.get(&id)?.clone(), file, changed_at })
    });
    Versions { found: old.collect(), missing, hidden: 0 }
}
