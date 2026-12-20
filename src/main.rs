#![forbid(unsafe_code)]

mod books;
mod cover;
mod music;
mod nfc;
mod panel;
mod playlist;

use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use std::{fs, thread};

const CARDS: &str = "/var/lib/tapofon-local/cards.json";
type Cards = BTreeMap<String, String>;
fn cards(file: &Path) -> Result<Cards> {
    let map: Cards = serde_json::from_slice(&fs::read(file)?)?;
    for (uid, path) in &map {
        ensure!(
            valid_uid(uid) && music::valid(path),
            "Invalid entry in cards.json"
        );
    }
    Ok(map)
}
fn valid_uid(uid: &str) -> bool {
    matches!(uid.len(), 8 | 14 | 20)
        && uid
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase())
}
fn bind(file: &Path, uid: &str, path: &str) -> Result<()> {
    let id = uid.to_ascii_uppercase();
    ensure!(
        valid_uid(&id),
        "Use 8, 14 or 20 hex digits without separators"
    );
    ensure!(music::valid(path), "Use a relative path under nas/");
    // Serialize concurrent updates on the device. Renaming a file changes its inode,
    // so take the lock on the containing directory instead of the card map.
    let directory = fs::File::open(file.parent().context("Missing map directory")?)?;
    directory
        .try_lock()
        .context("Another card update is in progress")?;
    let mut map = if file.try_exists()? {
        cards(file)?
    } else {
        Cards::new()
    };
    if let Some(old) = map.insert(id.clone(), path.to_owned()) {
        eprintln!("Replacing {id} (previous path: {old})");
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&map)? + "\n")?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o644))?;
    fs::File::open(&tmp)?.sync_all()?;
    fs::rename(tmp, file)?;
    directory.sync_all()?;
    println!("{id} → {path}");
    Ok(())
}

const POLL: Duration = Duration::from_millis(100);
const MAX_SELECTION_AGE: Duration = Duration::from_secs(16);

struct Selection {
    path: String,
    time: std::time::Instant,
}

type Inbox = tokio::sync::watch::Receiver<Option<Selection>>;
fn current(inbox: &Inbox) -> bool {
    matches!(inbox.has_changed(), Ok(false))
        && inbox
            .borrow()
            .as_ref()
            .is_some_and(|s| s.time.elapsed() < MAX_SELECTION_AGE)
}

async fn playback(mut inbox: Inbox) {
    while inbox.changed().await.is_ok() {
        let path = inbox.borrow_and_update().as_ref().map(|s| s.path.clone());
        if let Some(path) = path {
            if current(&inbox) && music::play(&path, || current(&inbox)).await.is_err() {
                eprintln!("Selection failed or superseded. Check tapofon-check and tap again.");
            }
        }
    }
}

fn scan(live: bool) -> Result<()> {
    let mut dev = nfc::Reader::open()?;
    let setting = match fs::read_to_string("/etc/tapofon/card-removal-ms") {
        Ok(value) => value,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "1500".into(),
        Err(e) => return Err(e.into()),
    };
    let delay = nfc::removal_delay(&setting)?;
    let mut gate = nfc::Gate::new(delay);
    let (sender, inbox) = tokio::sync::watch::channel(None);
    if live {
        // Keep polling SPI while an older selection waits on the mount or MPD.
        let executor = runtime()?;
        thread::Builder::new()
            .name("playback".into())
            .spawn(move || executor.block_on(playback(inbox)))?;
    }
    println!(
        "Remove the card. Confirming absence for at least {} ms.",
        delay.as_millis()
    );
    loop {
        let sample = dev.scan()?;
        match gate.update(sample, std::time::Instant::now()) {
            Some(nfc::Event::Ready) if !live => println!("Ready for a card"),
            Some(nfc::Event::Gap { reads, elapsed }) if !live => {
                println!(
                    "Read gap: {reads} empty polls, {} ms until the same card returned",
                    elapsed.as_millis()
                );
            }
            Some(nfc::Event::Selected(uid)) => {
                if live {
                    match cards(Path::new(CARDS)) {
                        Ok(map) => {
                            if let Some(path) = map.get(&uid) {
                                sender
                                    .send(Some(Selection {
                                        path: path.clone(),
                                        time: std::time::Instant::now(),
                                    }))
                                    .map_err(|_| anyhow::anyhow!("Playback worker unavailable"))?;
                            } else {
                                eprintln!("Unassigned card. Queue unchanged.");
                            }
                        }
                        Err(_) => eprintln!("Cannot read card assignments. Check cards.json."),
                    }
                } else {
                    println!("UID {uid}");
                }
            }
            _ => {}
        }
        thread::sleep(POLL);
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["scan"] => scan(false),
        ["play", path] => runtime()?.block_on(music::play(path, || true)),
        ["bind", uid, path] => bind(Path::new(CARDS), uid, path),
        ["run"] => scan(true),
        ["bookmarks"] => runtime()?.block_on(books::watch()),
        ["panel"] => panel::run(&runtime()?),
        ["--help"] | [] => {
            println!("tapofon scan | play 'nas/…' | bind UID 'nas/…' | run | panel | bookmarks");
            Ok(())
        }
        _ => bail!("Unknown arguments. Run tapofon --help"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn superseded_and_expired_taps_are_dropped() {
        let (tx, mut rx) = tokio::sync::watch::channel(None);
        assert!(!current(&rx));
        tx.send(Some(Selection {
            path: "nas/A".into(),
            time: std::time::Instant::now(),
        }))
        .unwrap();
        rx.borrow_and_update();
        assert!(current(&rx));
        tx.send(Some(Selection {
            path: "nas/B".into(),
            time: std::time::Instant::now(),
        }))
        .unwrap();
        assert!(!current(&rx));
        rx.borrow_and_update();
        assert!(current(&rx));
        tx.send(Some(Selection {
            path: "nas/C".into(),
            time: std::time::Instant::now() - MAX_SELECTION_AGE,
        }))
        .unwrap();
        rx.borrow_and_update();
        assert!(!current(&rx));
    }
    #[test]
    fn ids() {
        assert!(valid_uid("00112233"));
        assert!(!valid_uid("00:11:22"));
        assert!(!valid_uid("00ZZ2233"));
    }
    #[test]
    fn mapping() -> Result<()> {
        let p = std::env::temp_dir().join(format!("tapofon-{}.json", std::process::id()));
        bind(&p, "00abcdef", "nas/Żółć/01.flac")?;
        assert_eq!(cards(&p)?["00ABCDEF"], "nas/Żółć/01.flac");
        assert!(bind(&p, "00123456", "../abc").is_err());
        bind(&p, "00abcdef", "nas/Album")?;
        assert_eq!(cards(&p)?.len(), 1);
        fs::remove_file(p)?;
        Ok(())
    }
}
