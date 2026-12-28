//! What happened to a file or folder: who changed, moved or shared it, and when.

use std::collections::{BTreeSet, HashMap};

use axkit::prelude::*;
use raff_db::Db;
use raff_db::access::Level;
use raff_db::activity::{self, After, Did, Line};
use raff_db::files::Above;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime, serde::rfc3339};
use uuid::Uuid;

use crate::device::LoggedIn;
use crate::files::{Part, need};

/// So many names are in the answer. For the others the number is enough.
const MOST_NAMES: usize = 5;
/// The same thing again after a shorter time belongs together.
const TOGETHER: Duration = Duration::minutes(10);

#[derive(Serialize, ToSchema)]
struct Activity {
    /// The newest first.
    done: Vec<Done>,
    /// If there is more after these: ask for it with this as `after`.
    next: Option<String>,
}

/// One person did the same thing, once or many times.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Done {
    /// The last time.
    #[serde(with = "rfc3339")]
    at: OffsetDateTime,
    #[serde(with = "rfc3339")]
    first_at: OffsetDateTime,
    /// How often.
    times: usize,
    /// Nothing for a visitor with a link, or if Raff did it by itself.
    person: Option<String>,
    did: Did,
    /// With how many files and folders, and the first few of them.
    count: usize,
    items: Vec<Touched>,
    /// The old and the new name.
    old_name: Option<String>,
    new_name: Option<String>,
    /// From where to where it went. Only folders that I may open.
    from: Option<Above>,
    to: Option<Above>,
    /// For whom it was opened or closed, and how far.
    whom: Option<String>,
    level: Option<Level>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct Touched {
    id: Uuid,
    /// If it is not here any more, the name it had then.
    name: String,
    is_folder: bool,
    is_here: bool,
}

/// What happened to a file or folder, and to everything directly in it.
#[get("/api/items/{id}/activity")]
async fn activity(
    State(db): State<Db>,
    me: LoggedIn,
    Path(id): Path<Uuid>,
    Query(part): Query<Part>,
) -> ApiResult<Json<Activity>> {
    let item = need(&db, &me, id, Level::View).await?;
    let after: Option<After> = part.after()?;
    let mut lines = activity::of(&db, &item, after.as_ref(), part.most() + 1).await?;
    let next = part.cut::<_, After>(&mut lines)?;

    let ids = lines.iter().flat_map(|line| ["from", "to"].map(|key| id_in(line, key)));
    let ids: Vec<_> = ids.flatten().collect();
    let names = activity::names(&db, me.session.person, &ids).await?;
    let mut done: Vec<Done> = Vec::new();
    let mut items = BTreeSet::new(); // of the last one
    for line in lines {
        let one = Done::of(&line, &names, item.level);
        let Line { node: id, name, is_folder, is_here, .. } = line;
        if let Some(last) = done.last_mut().filter(|last| last.goes_on_with(&one)) {
            last.first_at = one.at;
            last.times += 1;
        } else {
            items.clear();
            done.push(one);
        }
        if let Some(last) = done.last_mut()
            && items.insert(id)
        {
            last.count += 1;
            if last.count <= MOST_NAMES {
                last.items.push(Touched { id, name, is_folder, is_here });
            }
        }
    }
    Ok(Json(Activity { done, next }))
}

impl Done {
    /// With nothing yet that it was done to.
    fn of(line: &Line, names: &HashMap<Uuid, String>, level: Level) -> Self {
        let text = |key| Some(line.detail.get(key)?.as_str()?.to_owned());
        let called = |key| Some(names.get(&id_in(line, key)?)?.clone());
        let folder = |key| Some(Above { id: id_in(line, key)?, name: called(key)? });
        let (mut old_name, mut new_name, mut from, mut to, mut whom) = Default::default();
        match line.did {
            // A name from before can say too much to somebody who may only look.
            Did::Renamed => {
                let may_know = |name: &String| level >= Level::Edit || *name == line.name;
                (old_name, new_name) = (text("from").filter(may_know), text("to").filter(may_know));
            }
            Did::Moved => (from, to) = (folder("from"), folder("to")),
            Did::AccessGiven => whom = called("to"),
            Did::AccessTaken => whom = called("from"),
            _ => {}
        }
        Self {
            at: line.at,
            first_at: line.at,
            times: 1,
            person: line.person.clone(),
            did: line.did,
            count: 0,
            items: vec![],
            old_name,
            new_name,
            from,
            to,
            whom,
            level: line.detail.get("level").and_then(|level| Level::deserialize(level).ok()),
        }
    }

    /// The other one is older.
    fn goes_on_with(&self, older: &Self) -> bool {
        let same = |it: &Self| {
            let folders = [&it.from, &it.to].map(|folder| folder.as_ref().map(|it| it.id));
            (it.did, it.person.clone(), folders, it.whom.clone(), it.level)
        };
        self.first_at - older.at < TOGETHER
            && !matches!(self.did, Did::Renamed | Did::VirusFound)
            && same(self) == same(older)
    }
}

/// The ID that the detail of this line has there.
fn id_in(line: &Line, key: &str) -> Option<Uuid> {
    line.detail.get(key)?.as_str()?.parse().ok()
}
