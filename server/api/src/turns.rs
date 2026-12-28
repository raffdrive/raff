//! What takes a lot of memory or work while somebody waits for it: films that are converted, and
//! pictures that are changed. Nobody can take all of it, and together they never need more than
//! there is.

use std::collections::HashMap;
use std::fs;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::available_parallelism;
use std::time::Duration;

use axkit::prelude::*;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, TryAcquireError};
use tokio::time::{sleep, timeout};
use uuid::Uuid;

/// So long somebody waits.
const WAIT: Duration = Duration::from_secs(30);

/// A person, or whoever opens a public link from one address.
pub type Somebody = (Uuid, Option<IpAddr>);

/// What the processors do. Each kind has places of its own, so many strange documents never stop a film.
#[derive(Clone, Copy)]
pub enum Work {
    /// Somebody watches it, or changes a picture.
    Now,
    /// A letter or a table that somebody wants to see.
    Document,
    /// Pictures of moments in a film. Nobody waits for them.
    Scenes,
}

/// A place that somebody has until this goes away.
pub type Turn = OwnedSemaphorePermit;

#[derive(Clone)]
pub struct Turns(Arc<Inner>);

struct Inner {
    /// In megabytes.
    memory: Arc<Semaphore>,
    most: u32,
    /// Each film that is converted right now takes up to four processors, and a picture one. A film is
    /// converted much faster than it plays, so everybody needs this only now and then.
    now: Arc<Semaphore>,
    documents: Arc<Semaphore>,
    scenes: Arc<Semaphore>,
    /// What each of them does at the same time.
    each: Mutex<HashMap<Somebody, Arc<Semaphore>>>,
}

impl Default for Turns {
    fn default() -> Self {
        let most = room(
            &fs::read_to_string("/sys/fs/cgroup/memory.max").unwrap_or_default(),
            &fs::read_to_string("/proc/meminfo").unwrap_or_default(),
        );
        Self::new(most, available_parallelism().map_or(1, Into::into) / 4)
    }
}

impl Turns {
    fn new(most: u32, processors: usize) -> Self {
        let places = |most| Arc::new(Semaphore::new(most));
        Self(Arc::new(Inner {
            memory: places(most as usize),
            most,
            now: places(processors.max(2)),
            documents: places(processors.max(2)),
            scenes: places(1),
            each: Mutex::default(),
        }))
    }

    /// Ask this first. Nobody gets much more than half of all places, however often they ask. To jump
    /// to another moment of a film needs a second one until the first has ended.
    pub async fn one_more(&self, who: Somebody) -> ApiResult<Turn> {
        let places = {
            let mut each = self.0.each.lock().unwrap_or_else(PoisonError::into_inner);
            each.retain(|_, places| Arc::strong_count(places) > 1);
            let places = each.entry(who);
            let most = self.0.most as usize / 600;
            Arc::clone(places.or_insert_with(|| Arc::new(Semaphore::new(most.max(3)))))
        };
        in_time(async { places.acquire_owned().await.ok() }).await
    }

    /// So many megabytes, or all if that is less.
    pub async fn memory(&self, megabytes: u32) -> ApiResult<Turn> {
        let Inner { memory, most, .. } = &*self.0;
        // Not one after the other: a film in 4K that waits would keep all small ones waiting too.
        in_time(async {
            loop {
                match Arc::clone(memory).try_acquire_many_owned(megabytes.min(*most)) {
                    Err(TryAcquireError::NoPermits) => sleep(Duration::from_millis(50)).await,
                    turn => return turn.ok(),
                }
            }
        })
        .await
    }

    /// One after the other.
    pub async fn processor(&self, work: Work) -> ApiResult<Turn> {
        let places = match work {
            Work::Now => &self.0.now,
            Work::Document => &self.0.documents,
            Work::Scenes => &self.0.scenes,
        };
        in_time(async { Arc::clone(places).acquire_owned().await.ok() }).await
    }
}

async fn in_time(turn: impl Future<Output = Option<Turn>>) -> ApiResult<Turn> {
    timeout(WAIT, turn).await.ok().flatten().ok_or_else(|| {
        let text = "The server has a lot to do right now. Try again in a minute.";
        ApiError::new(StatusCode::SERVICE_UNAVAILABLE, text)
    })
}

/// So many megabytes there are for this: all that the container has, without what Raff needs for
/// everything else. Outside of a container, half of the machine.
fn room(limit: &str, machine: &str) -> u32 {
    let limit = limit.trim().parse::<u64>().map(|bytes| bytes >> 20);
    let all = machine.split_whitespace().nth(1).and_then(|it| it.parse::<u64>().ok());
    let half = all.map_or(1024, |kilobytes| kilobytes >> 11);
    let room = limit.map_or(half, |limit| limit.saturating_sub(512).min(half * 2));
    u32::try_from(room).unwrap_or(u32::MAX).max(300) // enough for one film that is not in 4K
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_else_has_room_too() {
        let machine = "MemTotal:        8000000 kB\nMemFree:         1000000 kB";
        assert_eq!(room("2147483648\n", machine), 1536);
        assert_eq!(room("536870912\n", machine), 300);
        for no_limit in ["max\n", ""] {
            assert_eq!(room(no_limit, machine), 3906);
        }
        assert_eq!(room("99999999999999", machine), 7812, "more than there is");
        assert_eq!(room("", ""), 1024);
    }

    /// Nobody else can give a place back here, so it is the same after a longer time.
    async fn at_once<T>(turn: impl Future<Output = ApiResult<T>>) -> Option<T> {
        timeout(Duration::from_millis(200), turn).await.ok().map(Result::unwrap)
    }

    #[tokio::test]
    async fn nobody_takes_everything() {
        let turns = Turns::new(1536, 1);
        let (sam, link) = (Uuid::now_v7(), Uuid::now_v7());
        let mut mine = Vec::new();
        while let Some(turn) = at_once(turns.one_more((sam, None))).await {
            mine.push(turn);
        }
        assert_eq!(mine.len(), 3);
        for address in [[203, 0, 113, 7], [203, 0, 113, 8]] {
            drop(at_once(turns.one_more((link, Some(address.into())))).await.unwrap());
        }
        mine.pop();
        drop(at_once(turns.one_more((sam, None))).await.unwrap());
        drop(mine);
        drop(at_once(turns.one_more((link, None))).await.unwrap());
        assert_eq!(turns.0.each.lock().unwrap().len(), 1, "everybody else is forgotten");
    }

    #[tokio::test]
    async fn documents_never_stop_a_film() {
        let turns = Turns::new(1536, 1);
        let mut busy = Vec::new();
        for work in [Work::Document, Work::Scenes] {
            while let Some(turn) = at_once(turns.processor(work)).await {
                busy.push(turn);
            }
        }
        assert_eq!(busy.len(), 3);
        assert!(at_once(turns.processor(Work::Now)).await.is_some());
    }

    #[tokio::test]
    async fn a_big_one_that_waits_is_in_nobodys_way() {
        let turns = Turns::new(1536, 1);
        let big = turns.memory(1000).await.unwrap();
        let next = tokio::spawn({
            let turns = turns.clone();
            async move { turns.memory(1000).await.map(drop) }
        });
        sleep(Duration::from_millis(100)).await;
        drop(at_once(turns.memory(500)).await.expect("there is room for a small one"));
        drop(big);
        next.await.unwrap().unwrap();
        assert!(at_once(turns.memory(5000)).await.is_some(), "more than there is waits for all");
    }
}
