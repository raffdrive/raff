//! Tells people by mail what they have not seen on the website.

use std::time::{Duration, Instant};

use raff_db::Db;
use raff_db::news::{self, ToMail};
use tokio::time::sleep;

use crate::cleaning::Result;
use crate::letters;
use crate::login;
use crate::mail::{Post, Problem};

const PAUSE: Duration = Duration::from_secs(10);
const ROUND: Duration = Duration::from_mins(1);
/// The mail server does not work. The next try is after so long, then after twice as long.
const TROUBLE: Duration = Duration::from_mins(1);
const LONGEST: Duration = Duration::from_mins(30);

pub struct Telling {
    pub db: Db,
    pub post: Post,
}

impl Telling {
    pub async fn run(self) {
        let mut trouble = TROUBLE;
        loop {
            let pause = match self.all().await {
                Ok(true) => {
                    trouble = TROUBLE;
                    PAUSE
                }
                Ok(false) => {
                    let pause = trouble;
                    trouble = (trouble * 2).min(LONGEST);
                    pause
                }
                Err(error) => {
                    tracing::error!(%error, "cannot tell people the news, trying again");
                    TROUBLE
                }
            };
            sleep(pause).await;
        }
    }

    /// False if the mail server does not work.
    pub async fn all(&self) -> Result<bool> {
        let news = news::to_mail(&self.db).await?;
        if news.is_empty() {
            return Ok(true);
        }
        let Some(server) = self.post.open(&self.db).await.map_err(|e| e.message)? else {
            return Ok(true);
        };
        let Ok(server) = server else { return Ok(false) };
        let address = login::address(&self.db).await.map_err(|e| e.message)?;
        let began = Instant::now();
        let mut refused = None;
        for some in news.chunk_by(belong_together) {
            let Some((first, others)) = some.split_first() else { continue };
            if refused == Some(first.person) {
                continue;
            }
            if began.elapsed() > ROUND {
                break; // something new can be more important than the rest
            }
            let letter = letters::news(&address, first, others);
            match self.post.send(&server, (&first.to, &first.email), &letter).await {
                Ok(()) => {
                    let ids: Vec<_> = some.iter().map(|it| it.id).collect();
                    news::mailed(&self.db, &ids).await?;
                }
                Err(Problem::OnlyThis(_)) => {
                    news::mail_later(&self.db, first.person).await?;
                    refused = Some(first.person);
                }
                Err(Problem::All(_)) => return Ok(false),
            }
        }
        Ok(true)
    }
}

fn belong_together(a: &ToMail, b: &ToMail) -> bool {
    (a.person, a.kind, &a.by) == (b.person, b.kind, &b.by)
        && !matches!(a.kind, news::NewsKind::NewDevice)
}
