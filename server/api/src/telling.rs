//! Tells people by mail what they have not seen on the website.

use std::time::Duration;

use raff_db::Db;
use raff_db::news::{self, ToMail};
use tokio::time::sleep;

use crate::cleaning::Result;
use crate::letters;
use crate::login;
use crate::mail::{Post, Problem};

const PAUSE: Duration = Duration::from_secs(10);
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
        let Some(server) = self.post.server(&self.db).await.map_err(|e| e.message)? else {
            return Ok(true);
        };
        let news = news::to_mail(&self.db).await?;
        if news.is_empty() {
            return Ok(true);
        }
        let address = login::address(&self.db).await.map_err(|e| e.message)?;
        for some in news.chunk_by(belong_together) {
            let Some((first, others)) = some.split_first() else { continue };
            let letter = letters::news(&address, first, others);
            let sent = self.post.send(&server, (&first.to, &first.email), &letter).await;
            if let Err(Problem::All(_)) = sent {
                return Ok(false);
            }
            let ids: Vec<_> = some.iter().map(|it| it.id).collect();
            news::mailed(&self.db, &ids).await?;
        }
        Ok(true)
    }
}

fn belong_together(a: &ToMail, b: &ToMail) -> bool {
    (a.person, a.kind, &a.by) == (b.person, b.kind, &b.by)
        && !matches!(a.kind, news::Kind::NewDevice)
}
