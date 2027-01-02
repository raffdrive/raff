//! `raff migrate nextcloud` and `raff migrate opencloud`: everybody of an old cloud moves together.
//! Their files always come. What else comes is up to whoever moves, and what cannot come is said.
//! It changes nothing in the old cloud, and it can run again and again.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use axkit::prelude::{ApiError, ApiResult, StatusCode};
use clap::{Args, ValueEnum};
use indicatif::{DecimalBytes, HumanCount};
use raff_core::disk::Disk;
use raff_core::vault::Vault;
use raff_core::{key, name, password};
use raff_db::access::{self, Level};
use raff_db::actions::{self, What};
use raff_db::changes::{self, Kind};
use raff_db::files::{self, Node};
use raff_db::links::{self, Link};
use raff_db::{Db, PgExecutor, Tx, drives, groups, invitations, lists, people, saving, tags};
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;
use walkdir::WalkDir;

use crate::device::LoggedIn;
use crate::import::{Done, Import};
use crate::links::place;
use crate::login::{checked_email, checked_name};
use crate::people::link_for;
use crate::tags::{MOST, checked};

const CLOSED: &str =
    "a folder in it or above it is closed for some people, and Raff has no such rule";

const DEAD: &str =
    "it does not open in the old cloud any more, or whoever shared it is switched off there";
const STILL: &str =
    "But it came before, and is still open in Raff. Close it there if that is wrong";

pub mod nextcloud;
pub mod opencloud;

/// What can come besides the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, ValueEnum)]
pub enum Part {
    /// An account for everybody who has none yet. At the end there is a link for each of them, to
    /// choose a password or log in with an SSO
    Accounts,
    /// Groups with the people in them
    Groups,
    /// Team folders of Nextcloud and spaces of OpenCloud, with who may open them
    SharedDrives,
    /// What people shared with other people and groups
    Shares,
    /// Public links, with their passwords and end dates
    Links,
    /// Older versions of files. They can need a lot of room
    Versions,
    /// What people marked as a favourite
    Starred,
    /// Tags. In Raff a tag belongs to one person: to the owner of the file
    Tags,
    /// All of the above
    All,
}

impl Part {
    /// As it is typed.
    pub fn word(self) -> String {
        self.to_possible_value().map(|value| value.get_name().to_owned()).unwrap_or_default()
    }
}

#[derive(Debug, Default, Args)]
pub struct Wishes {
    /// What comes besides the files, with commas: `--with accounts,shares`
    #[arg(long, value_enum, value_delimiter = ',', value_name = "PARTS")]
    pub with: Vec<Part>,
    /// Only the files of this person, or of this shared drive. Can be there more than once
    #[arg(long, value_name = "NAME")]
    pub only: Vec<String>,
    /// Somebody has another email in Raff, or none in the old cloud: `--person ida=ida@example.com`.
    /// Can be there more than once
    #[arg(long, value_name = "NAME=EMAIL", value_parser = two)]
    pub person: Vec<(String, String)>,
    /// Only say what would happen, and change nothing
    #[arg(long)]
    pub dry_run: bool,
}

fn two(text: &str) -> Result<(String, String), String> {
    let (name, email) = text.rsplit_once('=').ok_or("write it as name=email")?;
    Ok((name.into(), checked_email(email).map_err(|e| e.message)?.into()))
}

/// Everything an old cloud knows, besides what is in the files. The same for every cloud.
pub struct Cloud {
    pub people: Vec<Person>,
    pub groups: Vec<Group>,
    pub spaces: Vec<Space>,
    pub shares: Vec<Share>,
    pub links: Vec<OldLink>,
    pub stars: Vec<(String, Place)>,
    pub tags: Vec<(String, Place)>,
    /// Here somebody may do less than in the folder above. Raff has no such rule.
    pub rules: Vec<Place>,
    pub left: Vec<Left>,
    /// The older versions in one of the spaces. The second word says whether they are wanted, or
    /// only counted.
    pub versions: Box<dyn Fn(usize, bool) -> Versions + Send + Sync>,
}

#[derive(Default)]
pub struct Versions {
    pub found: Vec<Version>,
    /// What could not be read, and why.
    pub missing: Vec<String>,
    /// So many belong to files that others can open, who could not see older versions there.
    pub hidden: usize,
}

/// Something that cannot come.
pub struct Left {
    /// Only said if this part is wanted. Without one: always.
    pub part: Option<Part>,
    /// Only said if the files of this space come.
    pub space: Option<usize>,
    /// What it is, and why it cannot come.
    pub why: String,
}

pub struct Person {
    pub id: String,
    /// What they type to log in.
    pub login: String,
    pub name: String,
    pub email: Option<String>,
    pub is_off: bool,
    /// Somebody from outside, who may only open what is shared with them.
    pub is_guest: bool,
}

pub struct Group {
    pub id: String,
    pub name: String,
    pub people: Vec<String>,
}

/// The files of one person, or of a team.
#[derive(Debug)]
pub struct Space {
    pub folder: PathBuf,
    /// The ID of a person. Nobody: it becomes a shared drive.
    pub owner: Option<String>,
    pub name: String,
    /// Who may open a shared drive.
    pub members: Vec<(Who, Level)>,
}

impl Space {
    /// As people know it: "ida: Trip/plan.txt".
    pub fn says(&self, path: &str) -> String {
        if path.is_empty() { self.name.clone() } else { format!("{}: {path}", self.name) }
    }
}

/// A person or a group of the old cloud, by ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Who {
    Person(String),
    Group(String),
}

/// A file or folder in one of the spaces.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub space: usize,
    pub path: String,
}

pub struct Share {
    pub at: Place,
    pub with: Who,
    pub level: Level,
    pub is_dead: bool,
}

pub struct OldLink {
    pub at: Place,
    pub token: String,
    pub password_hash: Option<String>,
    pub expires_at: Option<OffsetDateTime>,
    pub is_dead: bool,
}

pub struct Version {
    /// Of which file in the space.
    pub path: String,
    pub file: PathBuf,
    pub changed_at: OffsetDateTime,
}

pub struct Migration {
    pub db: Db,
    pub disk: Disk,
    pub vault: Vault,
    pub cloud: Cloud,
    pub wishes: Wishes,
}

/// What happened. In a dry run: what would happen.
#[derive(Debug, Default)]
pub struct Report {
    pub files: Done,
    /// A line for each person and each shared drive.
    pub spaces: Vec<String>,
    /// How many of each part came. What was there already does not count.
    pub came: BTreeMap<Part, usize>,
    /// How many of each part could come, but nobody asked for them.
    pub not_asked: BTreeMap<Part, usize>,
    /// What stays in the old cloud although somebody asked for it, and why.
    pub behind: Vec<String>,
    /// New accounts, each with its link.
    pub invited: Vec<(String, String)>,
}

impl Report {
    fn add(&mut self, part: Part, is_wanted: bool, count: usize) {
        let parts = if is_wanted { &mut self.came } else { &mut self.not_asked };
        if count > 0 {
            *parts.entry(part).or_default() += count;
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = |title: &str, lines: Vec<String>| {
            if lines.is_empty() {
                return Ok(());
            }
            writeln!(f, "\n{title}")?;
            lines.iter().try_for_each(|line| writeln!(f, "  {line}"))
        };
        let count = |(part, count): (&Part, &usize)| format!("{}: {count}", part.word());
        let parts: Vec<_> = self.not_asked.keys().map(|part| part.word()).collect();
        let mut files = self.spaces.clone();
        let before = self.files.before;
        files.extend((before > 0).then(|| format!("{before} were there already")));
        list("Files", files)?;
        let newer = self.files.newer.iter().map(|file| file.display().to_string());
        list("Changed in Raff since then, so these stay as they are", newer.collect())?;
        list("Comes too", self.came.iter().map(count).collect())?;
        list("Please look at these. They did not come, or are different now", self.behind.clone())?;
        let title = format!(
            "Stays in the old cloud, because you did not ask for it. Bring it with --with {}",
            parts.join(",")
        );
        list(&title, self.not_asked.iter().map(count).collect())?;
        list("Went wrong", self.files.missing.clone())?;
        let links = self.invited.iter().map(|(email, link)| format!("{email}  {link}"));
        list("New accounts. Give everybody their link. It works once, for 7 days", links.collect())
    }
}

/// Where a space goes, and who puts it there: somebody who may manage it.
struct Target {
    me: LoggedIn,
    /// Nothing in a dry run, if it is not there yet.
    folder: Option<Uuid>,
}

/// Who and what of the old cloud is which in Raff.
#[derive(Default)]
struct Known {
    people: HashMap<String, Uuid>,
    /// The email of everybody in `people`.
    emails: HashMap<String, String>,
    /// Who is switched off there. They get their own files, but nothing of others.
    off: HashSet<String>,
    groups: HashMap<String, Uuid>,
    /// By the number of the space. Without one, its files do not come.
    targets: HashMap<usize, Target>,
    /// People and groups that a dry run only thinks of.
    made_up: HashSet<Uuid>,
}

impl Known {
    fn think_of_one(&mut self) -> Uuid {
        let id = Uuid::now_v7();
        self.made_up.insert(id);
        id
    }

    /// A person or a group.
    fn who(&self, who: &Who) -> Option<(Option<Uuid>, Option<Uuid>)> {
        match who {
            Who::Person(id) if self.off.contains(id) => None,
            Who::Person(id) => self.people.get(id).map(|id| (Some(*id), None)),
            Who::Group(id) => self.groups.get(id).map(|id| (None, Some(*id))),
        }
    }
}

impl Migration {
    /// If something is wrong with one file or one share, the others still come.
    pub async fn run(&self, report: &mut Report) -> ApiResult<()> {
        self.check_names()?;
        let admin = people::first_admin(&self.db).await?.ok_or_else(|| {
            ApiError::conflict(
                "This Raff is new. Open it in a browser first and make your account.",
            )
        })?;
        let mut known = Known::default();
        self.people(&mut known, report).await?;
        self.groups(&mut known, report).await?;
        for (at, space) in self.cloud.spaces.iter().enumerate() {
            if self.is_asked(space) {
                self.space(at, space, &admin, &mut known, report).await?;
            }
        }
        self.shares(&known, report).await?;
        self.links(&known, report).await?;
        self.stars(&known, report).await?;
        self.tags(&known, report).await?;
        for left in &self.cloud.left {
            if left.part.is_none_or(|part| self.wants(part))
                && left.space.is_none_or(|space| known.targets.contains_key(&space))
            {
                report.behind.push(left.why.clone());
            }
        }
        self.invitations(&known, report).await
    }

    /// A link for everybody who cannot log in yet and has none. It comes at the end: if something
    /// stops the command before that, the next time still says all of them.
    async fn invitations(&self, known: &Known, report: &mut Report) -> ApiResult<()> {
        if self.wishes.dry_run || !self.wants(Part::Accounts) {
            return Ok(());
        }
        let mut count = 0;
        for person in &self.cloud.people {
            let owns =
                |space: &Space| space.owner.as_ref() == Some(&person.id) && self.is_asked(space);
            if !self.wishes.only.is_empty() && !self.cloud.spaces.iter().any(owns) {
                continue;
            }
            let found = known.people.get(&person.id).zip(known.emails.get(&person.id));
            let Some((&id, email)) = found.filter(|_| !person.is_off) else { continue };
            if people::can_log_in(&self.db, &[id]).await? {
                continue;
            }
            if invitations::is_open(&self.db, id).await? {
                count += 1;
            } else {
                report.invited.push((email.clone(), link_for(&self.db, email).await?));
            }
        }
        if count > 0 {
            report.behind.push(format!("{count} people got a link before and have not used it yet. If one is lost, make a new one under Admin, People"));
        }
        Ok(())
    }

    fn wants(&self, part: Part) -> bool {
        self.wishes.with.contains(&part) || self.wishes.with.contains(&Part::All)
    }

    fn is_asked(&self, space: &Space) -> bool {
        self.wishes.only.is_empty() || self.wishes.only.contains(&space.name)
    }

    /// A name with a mistake in it must not look as if there was nothing to move.
    fn check_names(&self) -> ApiResult<()> {
        let people = self.cloud.people.iter().map(|person| &person.login);
        let people: HashSet<_> = people.collect();
        let spaces: HashSet<_> = self.cloud.spaces.iter().map(|space| &space.name).collect();
        let wrong = self.wishes.person.iter().map(|(name, _)| name).find(|it| !people.contains(it));
        let wrong = wrong.or_else(|| self.wishes.only.iter().find(|it| !spaces.contains(it)));
        wrong.map_or(Ok(()), |name| {
            Err(ApiError::not_found(format!("There is nobody and nothing called {name:?} there.")))
        })
    }

    /// Finds out by the email who has an account here, and makes the missing ones if that is wanted.
    async fn people(&self, known: &mut Known, report: &mut Report) -> ApiResult<()> {
        let given = |person: &Person| {
            self.wishes
                .person
                .iter()
                .find(|(name, _)| *name == person.login)
                .map(|(_, email)| email)
        };
        // What `--person` says counts more than what the old cloud says.
        let mut count = HashMap::<_, usize>::new();
        for person in &self.cloud.people {
            if let Some(email) = given(person).or(person.email.as_ref()) {
                let kinds = if given(person).is_some() { &[true, false][..] } else { &[false] };
                for kind in kinds {
                    *count.entry((*kind, email.to_lowercase())).or_default() += 1;
                }
            }
        }
        for person in &self.cloud.people {
            let Person { id, login, name, email, is_off, is_guest } = person;
            let owns = |space: &Space| space.owner.as_ref() == Some(id) && self.is_asked(space);
            let has_files = self.cloud.spaces.iter().any(owns);
            let mut no = |why: &str| {
                let what = if has_files { ", with all files" } else { "" };
                if has_files || self.wishes.only.is_empty() {
                    report.behind.push(format!("{login}{what}: {why}"));
                }
            };
            let Some(email) = given(person).or(email.as_ref()) else {
                no(&format!("no email there. Say it with --person {login}=<email>"));
                continue;
            };
            if count.get(&(given(person).is_some(), email.to_lowercase())) != Some(&1) {
                no(&format!(
                    "somebody else there has the email {email} too. Say who is who with --person {login}=<email>"
                ));
                continue;
            }
            let new = if let Some(found) = people::login(&self.db, email).await? {
                if *is_off {
                    known.off.insert(id.clone());
                    no(
                        "switched off there. So only their own files come, and nothing that others shared with them. What came before stays open, so perhaps switch them off in Raff too",
                    );
                }
                found.person
            } else if people::is_email_off(&self.db, email).await? {
                no("switched off in Raff");
                continue;
            } else if *is_off {
                if has_files {
                    no(
                        "switched off there, and no account in Raff. Make one if you want the files",
                    );
                }
                continue;
            } else if *is_guest {
                no(
                    "a guest there. Raff has no guests: with an account they could store and share files of their own. Make one if you want that, or send a link",
                );
                continue;
            } else if !has_files && !self.wishes.only.is_empty() {
                continue; // nobody asked for them
            } else if !self.wants(Part::Accounts) {
                if has_files {
                    no(&format!("nobody in Raff has the email {email}"));
                }
                report.add(Part::Accounts, false, 1);
                continue;
            } else {
                let (Ok(email), Ok(name)) = (checked_email(email), checked_name(name)) else {
                    no("the name or the email looks wrong");
                    continue;
                };
                let new = if self.wishes.dry_run {
                    known.think_of_one()
                } else {
                    self.invite(name, email).await?
                };
                report.add(Part::Accounts, true, 1);
                new
            };
            known.people.insert(id.clone(), new);
            known.emails.insert(id.clone(), email.trim().into());
        }
        Ok(())
    }

    async fn invite(&self, name: &str, email: &str) -> ApiResult<Uuid> {
        let mut tx = self.db.begin().await?;
        let taken = || ApiError::conflict("There is already an account with this email.");
        let person = people::add(&mut *tx, name, email, false).await?.ok_or_else(taken)?;
        let detail = json!({ "person": person, "name": name, "isAdmin": false });
        actions::add(&mut *tx, actions::Who::default(), What::PersonAdded, detail).await?;
        tx.commit().await?;
        Ok(person)
    }

    /// A group with the same name is the same group.
    async fn groups(&self, known: &mut Known, report: &mut Report) -> ApiResult<()> {
        let is_wanted = self.wants(Part::Groups);
        let is_said = is_wanted || self.wants(Part::Shares) || self.wants(Part::SharedDrives);
        let mut count = HashMap::<_, usize>::new();
        for group in &self.cloud.groups {
            *count.entry(group.name.trim().to_lowercase()).or_default() += 1;
        }
        for group in &self.cloud.groups {
            let mut no = |why: &str| {
                report.behind.extend(is_said.then(|| format!("The group {}: {why}", group.name)));
            };
            let Ok(name) = checked_name(&group.name) else {
                no("Raff cannot have a group with this name");
                continue;
            };
            // Together, each would see what belongs to the other.
            if count.get(&name.to_lowercase()) != Some(&1) {
                no("another group there has the same name. Give one of them another name first");
                continue;
            }
            // Everybody in it who has an account here.
            let people: Vec<_> = group.people.iter().map(|id| Who::Person(id.clone())).collect();
            let people: Vec<_> =
                people.iter().filter_map(|who| Some((who, known.who(who)?.0?))).collect();
            let found = groups::find(&self.db, name).await?;
            let mut inside = HashSet::new();
            if let Some(found) = found {
                known.groups.insert(group.id.clone(), found);
                let before: HashSet<_> = people.iter().map(|(_, id)| *id).collect();
                let mut more = Vec::new();
                for person in groups::members(&self.db, found).await? {
                    inside.insert(person.id);
                    if !before.contains(&person.id)
                        && !people::is_email_off(&self.db, &person.email).await?
                    {
                        more.push(person.name);
                    }
                }
                if !more.is_empty() {
                    no(&format!(
                        "it is in Raff already, and there {} can open what is shared with it too",
                        some(&more)
                    ));
                }
                let new = people.iter().filter(|(_, id)| !inside.contains(id));
                let new: Vec<_> = new.map(|(who, _)| self.called(who)).collect();
                if is_wanted && !new.is_empty() {
                    no(&format!(
                        "it is in Raff already. {} can now open what is shared with it there",
                        some(&new)
                    ));
                }
            }
            let without = group.people.len() - people.len();
            if is_wanted && without > 0 {
                no(&format!(
                    "{without} of its people do not come into it, because they have no account in Raff or are switched off"
                ));
            }
            report.add(Part::Groups, is_wanted, usize::from(found.is_none()));
            if !is_wanted {
                continue;
            }
            if self.wishes.dry_run {
                if found.is_none() {
                    let new = known.think_of_one();
                    known.groups.insert(group.id.clone(), new);
                }
                continue;
            }
            let mut tx = self.db.begin().await?;
            let id = match found {
                Some(id) => id,
                None => {
                    let gone = || ApiError::conflict("Somebody made the same group right now.");
                    let id = groups::add(&mut *tx, name).await?.ok_or_else(gone)?;
                    let detail = json!({ "group": id, "name": name });
                    actions::add(&mut *tx, actions::Who::default(), What::GroupAdded, detail)
                        .await?;
                    id
                }
            };
            for (_, person) in people.iter().filter(|(_, id)| !inside.contains(id)) {
                if groups::add_member(&mut *tx, id, *person).await? {
                    let detail = json!({ "group": id, "name": name, "person": person });
                    let who = actions::Who::default();
                    actions::add(&mut *tx, who, What::GroupPersonAdded, detail).await?;
                }
            }
            tx.commit().await?;
            known.groups.insert(group.id.clone(), id);
        }
        Ok(())
    }

    /// The files of one person or one team, with their older versions.
    async fn space(
        &self,
        at: usize,
        space: &Space,
        admin: &(Uuid, String),
        known: &mut Known,
        report: &mut Report,
    ) -> ApiResult<()> {
        let (person, folder) = match &space.owner {
            Some(owner) => {
                let Some(&person) = known.people.get(owner) else { return Ok(()) }; // it is said
                let home = drives::find_home(&self.db, person).await?;
                (person, home)
            }
            None if !self.wants(Part::SharedDrives) => {
                report.add(Part::SharedDrives, false, 1);
                return Ok(());
            }
            None => {
                let Ok(name) = checked_name(&space.name) else {
                    let why = "Raff cannot have a shared drive with this name";
                    report.behind.push(format!("{:?}: {why}", space.name));
                    return Ok(());
                };
                let same = |it: &&Space| it.owner.is_none() && it.name.trim() == name;
                if self.cloud.spaces.iter().filter(same).count() > 1 {
                    // Together, everybody would see the files of both.
                    let why = "another one there has the same name, so none of them came. Give one of them another name first";
                    report.behind.push(format!("{name}: {why}"));
                    return Ok(());
                }
                let found = drives::named(&self.db, name).await?;
                report.add(Part::SharedDrives, true, usize::from(found.is_none()));
                let folder = match found {
                    None if !self.wishes.dry_run => Some(self.drive(name).await?),
                    found => found,
                };
                self.members(folder, found.is_some(), (at, space), known, report).await?;
                (self.manager(space, folder, admin, known, report).await?, folder)
            }
        };
        let me = LoggedIn::on_the_server(person);
        let wants_versions = self.wants(Part::Versions);
        let Versions { found: versions, missing, hidden } =
            (self.cloud.versions)(at, wants_versions);
        if wants_versions {
            report.files.missing.extend(missing);
            if hidden > 0 {
                let why =
                    "because others can open these files, and could not see older versions there";
                report
                    .behind
                    .push(format!("{}: older versions did not come ({hidden}), {why}", space.name));
            }
        } else {
            report.add(Part::Versions, false, versions.len());
        }
        // So that it is clear who gets what: a wrong email would give them to somebody else.
        let email = space.owner.as_ref().and_then(|owner| known.emails.get(owner));
        let title = match email {
            Some(email) => format!("{}, now {email}", space.name),
            None => space.name.clone(),
        };
        if self.wishes.dry_run {
            if wants_versions {
                let done = &mut report.files;
                let count = Import::count_versions(&self.db, &versions, folder, done).await?;
                report.add(Part::Versions, true, count);
            }
            let (files, bytes) =
                Import::count(&self.db, &space.folder, folder, &mut report.files).await?;
            let (files, bytes) = (HumanCount(files), DecimalBytes(bytes));
            report.spaces.push(format!("{title}: {files} new, {bytes}"));
            known.targets.insert(at, Target { me, folder });
            return Ok(());
        }
        let to = match folder {
            Some(folder) => folder,
            None => drives::home(&self.db, person).await?,
        };
        let import = Import {
            db: self.db.clone(),
            disk: self.disk.clone(),
            me,
            from: space.folder.clone(),
            to,
            name: space.name.clone(),
        };
        let (before, versions_before) = (report.files.files, report.files.versions);
        let done = async {
            import.all(&mut report.files).await?;
            if wants_versions {
                import.versions(versions, &mut report.files).await?;
            }
            Ok(())
        };
        let done = done.await;
        report.add(Part::Versions, true, report.files.versions - versions_before);
        match done {
            // Only this drive is full. The others still come.
            Err(ApiError { status: StatusCode::INSUFFICIENT_STORAGE, message, .. }) => {
                report.files.missing.push(format!("{}: {message}", space.name));
            }
            done => done?,
        }
        let files = HumanCount(report.files.files - before);
        report.spaces.push(format!("{title}: {files} new"));
        known.targets.insert(at, Target { me: import.me, folder: Some(to) });
        Ok(())
    }

    /// Makes a shared drive and says where its top folder is.
    async fn drive(&self, name: &str) -> ApiResult<Uuid> {
        let mut tx = self.db.begin().await?;
        let (id, folder) = drives::add_shared(&mut *tx, name, None).await?;
        let detail = json!({ "drive": id, "name": name, "limitBytes": null });
        actions::add(&mut *tx, actions::Who::default(), What::DriveAdded, detail).await?;
        tx.commit().await?;
        Ok(folder)
    }

    /// Opens a shared drive for everybody who could open it before.
    async fn members(
        &self,
        folder: Option<Uuid>,
        is_there: bool,
        (at, space): (usize, &Space),
        known: &Known,
        report: &mut Report,
    ) -> ApiResult<()> {
        let has_rules = self.cloud.rules.iter().any(|rule| rule.space == at);
        if has_rules {
            let why = "parts of it are closed for some people, and Raff has no such rule. So only who manages it can open it. Please share it yourself";
            report.behind.push(format!("{}: {why}", space.name));
        }
        let before = match folder {
            Some(folder) => access::list(&self.db, folder).await?,
            None => vec![],
        };
        let (mut expected, mut new) = (HashMap::new(), Vec::new());
        for (member, level) in &space.members {
            if has_rules && *level < Level::Manage {
                continue;
            }
            let Some(who) = known.who(member) else {
                report.behind.push(self.nobody(&space.name, member));
                continue;
            };
            let most = expected.entry(who).or_insert(*level);
            *most = (*most).max(*level);
            if !before.iter().any(|it| (it.person, it.group) == who) {
                new.push(self.called(member));
            }
            if let (Some(folder), false) = (folder, self.wishes.dry_run) {
                access::add(&self.db, folder, who, *level, None).await?;
            }
        }
        // Nobody should be surprised who can see these files.
        let (mut more, mut less) = (Vec::new(), Vec::new());
        for it in before {
            match expected.get(&(it.person, it.group)) {
                Some(level) if it.level == *level => {}
                Some(level) if it.level < *level => less.push(it.name),
                _ => more.push(it.name),
            }
        }
        for (names, why) in [
            (more, "can do more in it than before"),
            (less, "can do less in it than before"),
            (new, "can open it now"),
        ] {
            if is_there && !names.is_empty() {
                let why = format!("it is in Raff already, and there {} {why}", some(&names));
                report.behind.push(format!("{}: {why}", space.name));
            }
        }
        Ok(())
    }

    /// Somebody has to manage it. If nobody does, that is the admin.
    async fn manager(
        &self,
        space: &Space,
        folder: Option<Uuid>,
        admin: &(Uuid, String),
        known: &Known,
        report: &mut Report,
    ) -> ApiResult<Uuid> {
        if let Some(folder) = folder {
            if let Some(person) = drives::manager(&self.db, folder).await? {
                return Ok(person);
            }
            if !self.wishes.dry_run {
                let (person, level) = (Some(admin.0), Level::Manage);
                access::give(&self.db, folder, person, None, level, admin.0).await?;
            }
        }
        let will =
            |(who, level): &(Who, Level)| *level == Level::Manage && known.who(who).is_some();
        if !(self.wishes.dry_run && space.members.iter().any(will)) {
            let why = format!("nobody here manages it, so {} does now", admin.1);
            report.behind.push(format!("{}: {why}", space.name));
        }
        Ok(admin.0)
    }

    /// The name of somebody, or of a group, in the old cloud.
    fn called(&self, who: &Who) -> String {
        let (people, groups) = (&self.cloud.people, &self.cloud.groups);
        let name = match who {
            Who::Person(id) => people.iter().find(|it| it.id == *id).map_or(id, |it| &it.login),
            Who::Group(id) => groups.iter().find(|it| it.id == *id).map_or(id, |it| &it.name),
        };
        name.clone()
    }

    fn nobody(&self, what: &str, who: &Who) -> String {
        let name = self.called(who);
        match who {
            Who::Person(id) if self.cloud.people.iter().any(|it| it.is_off && it.id == *id) => {
                format!("{what}: shared with {name}, who is switched off there")
            }
            Who::Person(_) => format!("{what}: shared with {name}, who has no account in Raff"),
            Who::Group(_) => format!("{what}: shared with the group {name}, which is not in Raff"),
        }
    }

    /// Everything of one part, if its files come: what it is called, where it is, and who owns it.
    /// Nothing if nobody asked for this part, or if the file is not in Raff.
    async fn find<'a>(
        &self,
        part: Part,
        at: &Place,
        known: &'a Known,
        report: &mut Report,
    ) -> ApiResult<Option<(String, Node, &'a LoggedIn)>> {
        let Some(space) = self.cloud.spaces.get(at.space).filter(|it| self.is_asked(it)) else {
            return Ok(None);
        };
        if !self.wants(part) {
            report.add(part, false, 1);
            return Ok(None);
        }
        let Some(target) = known.targets.get(&at.space) else { return Ok(None) };
        let what = space.says(&at.path);
        let me = target.me.session.person;
        let mut node = match target.folder {
            Some(folder) if at.path.is_empty() => files::find(&self.db, me, folder).await?,
            Some(folder) => {
                let path = name::normal(&at.path);
                let there = saving::there(&self.db, folder, &[path], &[], &[]).await?;
                match there.first() {
                    Some(there) => files::find(&self.db, me, there.id).await?,
                    None => None,
                }
            }
            None => None,
        };
        // It would be there.
        if node.is_none() && self.wishes.dry_run && space.folder.join(&at.path).exists() {
            node = Some(Node {
                id: Uuid::nil(),
                drive: Uuid::nil(),
                parent: (!at.path.is_empty()).then(Uuid::nil),
                is_folder: true,
                name: String::new(),
                level: Level::Owner,
            });
        }
        if node.is_none() {
            report
                .files
                .missing
                .push(format!("{what}: not in Raff, so its {} did not come", part.word()));
        }
        Ok(node.map(|node| (what, node, &target.me)))
    }

    async fn shares(&self, known: &Known, report: &mut Report) -> ApiResult<()> {
        let mut shares: Vec<_> = self.cloud.shares.iter().collect();
        // The one that allows most counts.
        shares.sort_by_key(|share| (share.is_dead, std::cmp::Reverse(share.level)));
        let mut seen = HashSet::new();
        for Share { at, with, level, is_dead } in shares {
            if !seen.insert((at, with)) {
                continue;
            }
            let Some((what, node, me)) = self.find(Part::Shares, at, known, report).await? else {
                continue;
            };
            let why = if *is_dead { Some(DEAD) } else { self.has_closed(at).then_some(CLOSED) };
            if let Some(why) = why {
                let is_open = match known.who(with) {
                    Some(who) => self.level(&self.db, node.id, who).await?.is_some(),
                    None => false,
                };
                let still = if is_open { format!(". {STILL}") } else { String::new() };
                report.behind.push(format!("{what}: {why}{still}"));
                continue;
            }
            let Some(who) = known.who(with) else {
                report.behind.push(self.nobody(&what, with));
                continue;
            };
            if who.0 == Some(me.session.person) {
                continue;
            }
            if node.id.is_nil() || who.0.or(who.1).is_some_and(|id| known.made_up.contains(&id)) {
                report.add(Part::Shares, true, 1);
                continue;
            }
            let mut tx = self.db.begin().await?;
            if access::add(&mut *tx, node.id, who, *level, Some(me.session.person)).await? {
                changes::add(&mut *tx, node.drive, &[node.id], Kind::Shared).await?;
                let detail = json!({ "name": node.name, "to": who.0.or(who.1), "level": level });
                actions::add_about(&mut *tx, me.who(), What::AccessGiven, &node, detail).await?;
                report.add(Part::Shares, true, 1);
            } else {
                let now = self.level(&mut *tx, node.id, who).await?.unwrap_or(*level);
                if now != *level {
                    let (name, how) =
                        (self.called(with), if now > *level { "more" } else { "less" });
                    report.behind.push(format!("{what}: {name} can do {how} with it in Raff than there. Change that in Raff if it is wrong"));
                }
            }
            self.end(tx).await?;
        }
        Ok(())
    }

    /// What somebody may do with this item in Raff, if it is shared with them right there.
    async fn level(
        &self,
        db: impl PgExecutor<'_>,
        item: Uuid,
        who: (Option<Uuid>, Option<Uuid>),
    ) -> ApiResult<Option<Level>> {
        let mut all = access::list(db, item).await?.into_iter();
        Ok(all.find(|it| it.is_here && (it.person, it.group) == who).map(|it| it.level))
    }

    /// Is this, something in it, or a folder above it closed for somebody?
    fn has_closed(&self, at: &Place) -> bool {
        let is_in = |path: &str, folder: &str| {
            let rest = path.strip_prefix(folder);
            rest.is_some_and(|it| folder.is_empty() || it.is_empty() || it.starts_with('/'))
        };
        self.cloud.rules.iter().any(|rule| {
            rule.space == at.space && (is_in(&rule.path, &at.path) || is_in(&at.path, &rule.path))
        })
    }

    /// A dry run tries everything too, but does not keep it.
    async fn end(&self, tx: Tx) -> ApiResult<()> {
        if !self.wishes.dry_run {
            tx.commit().await?;
        }
        Ok(())
    }

    /// The key of the new link is that of the old one. So old links go on working if Raff gets the
    /// old address.
    async fn links(&self, known: &Known, report: &mut Report) -> ApiResult<()> {
        let mut seen = HashSet::new();
        for old in self.cloud.links.iter().rev() {
            if old.is_dead && !self.wants(Part::Links) {
                continue;
            }
            let Some((what, node, me)) = self.find(Part::Links, &old.at, known, report).await?
            else {
                continue;
            };
            let closed =
                if old.is_dead { Some(DEAD) } else { self.has_closed(&old.at).then_some(CLOSED) };
            if let Some(why) = closed {
                let item = links::with_key(&self.db, &key::fingerprint(&old.token)).await?;
                let still = if item.is_some() { format!(". {STILL}") } else { String::new() };
                report.behind.push(format!("{what}: {why}{still}"));
                continue;
            }
            let why = if node.parent.is_none() {
                Some("Raff has no links to a whole drive")
            } else if old.password_hash.as_deref().is_some_and(|hash| !password::is_known(hash)) {
                Some("its link has a password that Raff cannot check. Please make a new link")
            } else if !seen.insert(&old.at) {
                Some("it has more than one link, and only the newest one came")
            } else {
                let has_link = links::with_key(&self.db, &key::fingerprint(&old.token)).await?;
                match has_link {
                    Some(item) if item == node.id => {
                        let now = links::of(&self.db, node.id).await?;
                        let is_same = now.is_none_or(|it| {
                            (it.password_hash, it.expires_at)
                                == (old.password_hash.clone(), old.expires_at)
                        });
                        if is_same {
                            continue;
                        }
                        Some(
                            "its link has another password or end date in Raff than there. Change that in Raff if it is wrong",
                        )
                    }
                    Some(_) => {
                        Some("somebody moved or deleted it in Raff, and its link stays there")
                    }
                    None if links::of(&self.db, node.id).await?.is_some() => {
                        Some("it has another link in Raff already, so the old one does not work")
                    }
                    None => None,
                }
            };
            if let Some(why) = why {
                report.behind.push(format!("{what}: {why}"));
                continue;
            }
            report.add(Part::Links, true, 1);
            if self.wishes.dry_run {
                continue;
            }
            let mut tx = self.db.begin().await?;
            files::lock(&mut *tx, node.id).await?;
            let id = Uuid::now_v7();
            let key_locked = self.vault.lock(&place(id), &old.token);
            let link = Link {
                id,
                key_locked: key_locked.ok_or_else(|| ApiError::internal("cannot lock a key"))?,
                password_hash: old.password_hash.clone(),
                expires_at: old.expires_at,
                created_by: String::new(),
                opened: 0,
                last_opened_at: None,
            };
            let (key, person) = (key::fingerprint(&old.token), me.session.person);
            links::save(&mut *tx, node.id, &link, &key, person).await?;
            changes::add(&mut *tx, node.drive, &[node.id], Kind::Shared).await?;
            let expires_at = link.expires_at.map(|at| at.to_string());
            let detail = json!({ "name": node.name, "hasPassword": link.password_hash.is_some(), "expiresAt": expires_at });
            actions::add_about(&mut *tx, me.who(), What::LinkMade, &node, detail).await?;
            tx.commit().await?;
        }
        Ok(())
    }

    async fn stars(&self, known: &Known, report: &mut Report) -> ApiResult<()> {
        for (person, at) in &self.cloud.stars {
            let found = self.find(Part::Starred, at, known, report).await?;
            let (Some((_, node, _)), Some(&person)) = (found, known.people.get(person)) else {
                continue;
            };
            if files::find(&self.db, person, node.id).await?.is_none() {
                // What somebody cannot open any more needs no star.
                report.add(Part::Starred, true, usize::from(self.wishes.dry_run));
                continue;
            }
            let mut tx = self.db.begin().await?;
            let is_new = lists::star(&mut *tx, person, node.id).await?;
            self.end(tx).await?;
            report.add(Part::Starred, true, usize::from(is_new));
        }
        Ok(())
    }

    async fn tags(&self, known: &Known, report: &mut Report) -> ApiResult<()> {
        for (tag, at) in &self.cloud.tags {
            let Some((what, node, me)) = self.find(Part::Tags, at, known, report).await? else {
                continue;
            };
            let Ok(name) = checked(tag) else {
                report.behind.push(format!("{what}: the tag {tag:?} is too long"));
                continue;
            };
            if node.id.is_nil() {
                report.add(Part::Tags, true, 1);
                continue;
            }
            let (mut tx, person) = (self.db.begin().await?, me.session.person);
            let Some(id) = tags::add(&mut *tx, person, name, MOST).await? else {
                let why = format!("the tag {tag:?}, because one person can have {MOST} tags");
                report.behind.push(format!("{what}: {why}"));
                continue;
            };
            let is_new = tags::put_on(&mut *tx, person, id, node.id).await?;
            self.end(tx).await?;
            report.add(Part::Tags, true, usize::from(is_new == Some(true)));
        }
        Ok(())
    }
}

/// All files in a folder, and what could not be read. Nothing if there is no such folder.
fn walk(folder: &Path) -> (Vec<PathBuf>, Vec<String>) {
    let (mut files, mut missing) = (Vec::new(), Vec::new());
    if folder.symlink_metadata().is_ok_and(|about| about.is_dir()) {
        for entry in WalkDir::new(folder) {
            match entry {
                Ok(entry) if entry.file_type().is_file() => files.push(entry.into_path()),
                Ok(_) => {}
                Err(error) => missing.push(error.to_string()),
            }
        }
    }
    (files, missing)
}

/// "Ida, Omar and 3 more".
fn some(names: &[String]) -> String {
    let first: Vec<_> = names.iter().take(5).map(String::as_str).collect();
    match names.len().saturating_sub(first.len()) {
        0 => first.join(", "),
        more => format!("{} and {more} more", first.join(", ")),
    }
}
