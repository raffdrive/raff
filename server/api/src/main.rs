use std::net::SocketAddr;
use std::path::PathBuf;

use axkit::telemetry;
use raff_api::cleaning::Cleaner;
use raff_api::device::Proxies;
use raff_api::drives::FixedLimit;
use raff_api::export::Export;
use raff_api::import::{Done, Import};
use raff_api::login::{SetupCode, is_set_up};
use raff_api::looking::Looking;
use raff_api::mail::MailServer;
use raff_api::newest::Newest;
use raff_api::people::link_for;
use raff_api::scanning::Scanning;
use raff_api::trash::KeepDays;
use raff_api::{Env, Ports, Storage, env, push};
use raff_core::cache::Cache;
use raff_core::disk::{Disk, cannot_use};
use raff_core::{helper::Helper, key, password, scanner::Scanner, vault::Vault};
use raff_db::cleaning;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Every setting can be changed with an environment variable, such as `RAFF__DATABASE__URL`.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Config {
    /// The folder for everything that is not in the database.
    data: PathBuf,
    /// The folder for small pictures and the search. Raff can make all of it again, so it needs no
    /// backup. Best on a fast disk. Without one: `cache` in the folder above.
    cache: Option<PathBuf>,
    storage: StorageConfig,
    scanner: ScannerConfig,
    http: Http,
    database: Database,
    sso: env::Sso,
    mail: MailServer,
    push: push::Rules,
    search: env::Search,
    links: env::Links,
    /// Look for a newer version once a day, so the settings can say it.
    updates: bool,
    telemetry: telemetry::Config,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data: "data".into(),
            cache: None,
            storage: StorageConfig::default(),
            scanner: ScannerConfig::default(),
            http: Http::default(),
            database: Database::default(),
            sso: env::Sso::default(),
            mail: MailServer::default(),
            push: push::Rules::default(),
            search: env::Search::default(),
            links: env::Links::default(),
            updates: true,
            telemetry: telemetry::Config::default(),
        }
    }
}

impl Config {
    fn keep_free(&self) -> u64 {
        self.storage.keep_free_mb * 1024 * 1024
    }

    fn disk(&self) -> Result<Disk, String> {
        Disk::open(&self.data, self.keep_free()).map_err(|e| cannot_use(&self.data, &e))
    }

    fn looking(&self) -> Looking {
        let folder = self.cache.clone().unwrap_or_else(|| self.data.join("cache"));
        let helper = Helper::find();
        let models = helper.as_ref().map(Helper::models).unwrap_or_default();
        Looking::new(Cache::new(folder, self.keep_free()), helper, models)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StorageConfig {
    /// So many megabytes stay free on the disk. Uploads stop before that.
    keep_free_mb: u64,
    /// So many days things stay in the trash, and older versions of a file after a newer one.
    keep_deleted_days: i32,
    /// So many gigabytes fit into every drive that has no limit of its own.
    drive_limit_gb: Option<u32>,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self { keep_free_mb: 1024, keep_deleted_days: 30, drive_limit_gb: None }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct ScannerConfig {
    /// Where ClamAV is, such as `clamav:3310`. Without it nothing is scanned.
    clamav: String,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Http {
    address: SocketAddr,
    /// How many proxies are in front, such as Caddy or Traefik. Without one: 0.
    proxies: usize,
}

impl Default for Http {
    fn default() -> Self {
        Self { address: ([0, 0, 0, 0], 8480).into(), proxies: 1 }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Database {
    url: String,
}

impl Default for Database {
    fn default() -> Self {
        Self { url: "postgres://raff:raff@localhost/raff".into() }
    }
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let config: Config = axkit::config::load("RAFF", &[]).map_err(|e| e.to_string())?;
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<_> = words.iter().map(String::as_str).collect();
    if words == ["health"] {
        return health(config.http.address.port()).await;
    }
    let _logs = telemetry::init("raff", &config.telemetry);
    let db = raff_db::connect(&config.database.url)
        .await
        .map_err(|e| format!("cannot open the database: {e}"))?;
    match words[..] {
        [] => {}
        // For the only admin who lost their password: whoever has the server gets in again.
        ["link", email] => {
            println!("{}", link_for(&db, email).await.map_err(|e| e.to_string())?);
            return Ok(());
        }
        ["check"] => {
            return check(&Cleaner { db, disk: config.disk()?, days: 0 }).await;
        }
        ["export", folder] => {
            let done = Export { db, disk: config.disk()? }.all(folder.as_ref()).await?;
            println!("{} files are in {folder:?} now.", done.files);
            return match done.missing {
                0 => Ok(()),
                missing => Err(format!("{missing} things are missing, see above")),
            };
        }
        ["import", folder, email] => {
            let import = Import::new(db, config.disk()?, folder.as_ref(), email).await?;
            let mut done = Done::default();
            let all = import.all(&mut done).await;
            done.missing.iter().for_each(|missing| println!("missing: {missing}"));
            println!("{} files are new. {} were there already.", done.files, done.before);
            if done.newer > 0 {
                println!("{} were changed in Raff since then, and stay as they are.", done.newer);
            }
            all.map_err(|e| e.message)?;
            return match done.missing.len() {
                0 => Ok(()),
                missing => Err(format!("{missing} things are missing, see above")),
            };
        }
        _ => {
            let words = [
                "raff",
                "raff health",
                "raff check",
                "raff link <email>",
                "raff export <folder>",
                "raff import <folder> <email>",
            ];
            return Err(format!("use: {}", words.join(", or ")));
        }
    }
    let links = config.links.clone().check()?;
    let update = raff_db::update(&db).await;
    update.map_err(|e| format!("the update failed. The version before still works: {e}"))?;
    config.sso.start(&db).await?;
    config.search.start(&db).await?;
    let limit = config.storage.drive_limit_gb.map(|gb| i64::from(gb) * 1024 * 1024 * 1024);
    let limit = FixedLimit(limit);
    limit.start(&db).await?;
    let vault = std::fs::create_dir_all(&config.data).and_then(|()| Vault::open(&config.data));
    let vault = vault.map_err(|e| cannot_use(&config.data, &e))?;
    let disk = config.disk()?;
    let looking = config.looking();
    // After a restore, or if a disk is not there. Better no Raff at all than an empty one.
    let newest = cleaning::newest(&db).await.map_err(|e| e.to_string())?;
    if !newest.is_empty() && !newest.iter().any(|path| disk.has(path)) {
        let data = &config.data;
        return Err(format!("the files of this database are not in {data:?}. Is the disk there?"));
    }
    let code = SetupCode(key::to_type(2).map_err(|e| e.to_string())?.into());
    if !is_set_up(&db).await.map_err(|e| e.to_string())? {
        tracing::warn!("this Raff is new. Open it in a browser and type this code: {}", code.0);
    }
    password::is_right(String::new(), None).await; // the first one is slower, so do it now
    let scanner = config.scanner.clamav;
    let storage = Storage {
        disk,
        keep: KeepDays(config.storage.keep_deleted_days),
        limit,
        scanning: Scanning::with((!scanner.is_empty()).then_some(Scanner(scanner))),
        looking,
    };
    let port = links.port;
    let proxies = Proxies(config.http.proxies);
    let env = Env {
        sso: config.sso,
        mail: config.mail,
        push: config.push,
        search: config.search,
        newest: if config.updates { Newest::at_home() } else { Newest::default() },
        links,
    };
    let Ports { mut everything, links } = raff_api::server(db, vault, storage, proxies, code, env)?;
    let address = config.http.address;
    if let Some(port) = port {
        let address = SocketAddr::new(address.ip(), port);
        // It hears by itself that Raff stops, and then lets downloads finish.
        everything = everything.task("links", move |_| links.serve(address));
    }
    everything.serve(address).await
}

/// `raff check`: does the disk have what the database says?
async fn check(cleaner: &Cleaner) -> Result<(), String> {
    let unknown = cleaner.unknown().await.map_err(|e| e.to_string())?;
    if !unknown.is_empty() {
        println!("These files came after the backup that was restored. Nobody can open them:");
        unknown.iter().for_each(|path| println!("  files/{path}"));
    }
    match cleaner.check_all().await.map_err(|e| e.to_string())? {
        0 => println!("Every byte is still what was saved."),
        damaged => return Err(format!("{damaged} files on the disk are damaged")),
    }
    Ok(())
}

/// `raff health`, for Docker: is the Raff in this container ready?
async fn health(port: u16) -> Result<(), String> {
    let ask = async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
        stream.write_all(b"GET /readyz HTTP/1.0\r\n\r\n").await?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = ask.await.map_err(|e| e.to_string())?;
    answer.contains(" 200 ").then_some(()).ok_or(answer)
}
