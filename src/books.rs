//! The independent MPD observer never starts playback. Only a deliberate
//! selection can seek to a saved chapter. The NAS always stays read-only.
use crate::music;
use anyhow::{ensure, Result};
use mpd_client::{
    commands as cmd,
    responses::{PlayState, Status},
};
use std::{
    fs,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::time::{sleep, timeout};

const STORE: &str = "/var/lib/tapofon-local/bookmarks";
const LIMIT: u64 = 4 * 1024 * 1024;
type Record = (u8, Vec<String>, usize, u64);

fn book(files: &[String]) -> bool {
    !files.is_empty()
        && files.iter().all(|p| {
            music::valid(p)
                && (p.starts_with("nas/Audiobooki/") || p.starts_with("nas/Audiobooks/"))
        })
}

// Stable FNV-1a file name. The record also contains the complete ordered
// queue so a changed chapter list cannot seek into the wrong recording.
fn name(dir: &Path, files: &[String]) -> PathBuf {
    let mut key = 14695981039346656037u64;
    for b in files.iter().flat_map(|p| p.bytes().chain([0])) {
        key = (key ^ u64::from(b)).wrapping_mul(1099511628211);
    }
    dir.join(format!("{key:016x}.json"))
}
fn load(dir: &Path, files: &[String]) -> Option<(usize, u64)> {
    if !book(files) {
        return None;
    }
    let file = name(dir, files);
    if fs::metadata(&file).ok()?.len() > LIMIT {
        return None;
    }
    let (version, tracks, index, seconds): Record =
        serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    (version == 1 && tracks == files && index < files.len() && seconds <= u32::MAX as u64)
        .then_some((index, seconds))
}

pub async fn resume(files: &[String]) -> Result<(usize, u64)> {
    if !book(files) {
        return Ok((0, 0));
    }
    let tracks = files.to_vec();
    Ok(
        tokio::task::spawn_blocking(move || load(Path::new(STORE), &tracks))
            .await?
            .unwrap_or_default(),
    )
}

fn save(dir: &Path, files: &[String], position: Option<(usize, u64)>) -> Result<()> {
    let target = name(dir, files);
    if let Some((index, seconds)) = position {
        ensure!(book(files) && index < files.len(), "Invalid bookmark");
        let bytes = serde_json::to_vec(&(1, files, index, seconds))?;
        ensure!(bytes.len() as u64 <= LIMIT, "Bookmark too large");
        let tmp = target.with_extension("tmp");
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        fs::rename(tmp, target)?;
    } else if target.try_exists()? {
        fs::remove_file(target)?;
    }
    fs::File::open(dir)?.sync_all()?;
    Ok(())
}

#[derive(Default)]
struct Observer {
    version: Option<u32>,
    files: Vec<String>,
    last: Option<(usize, u64)>,
    saved: Option<(usize, u64)>,
    near_end: bool,
    paused: bool,
    ending: Option<usize>,
}
impl Observer {
    fn flush(&mut self, position: Option<(usize, u64)>) -> Result<()> {
        if self.saved != position || position.is_none() {
            save(Path::new(STORE), &self.files, position)?;
            self.saved = position;
        }
        Ok(())
    }
    fn finish(&mut self, natural: bool) -> Result<()> {
        if self.last.is_some() {
            self.flush(if natural { None } else { self.last })?;
            // After a stop the place still counts. A new queue is also stopped at first.
            if natural {
                self.last = None;
            }
        }
        self.near_end = false;
        Ok(())
    }
    fn observe(&mut self, s: &Status) -> Result<()> {
        if self.files.is_empty() {
            return Ok(());
        }
        if s.state == PlayState::Stopped {
            return self.finish(self.near_end && s.error.is_none());
        }
        let Some((pos, _)) = s.current_song else {
            return Ok(());
        };
        let Some(elapsed) = s.elapsed else {
            return Ok(());
        };
        if pos.0 >= self.files.len() {
            return Ok(());
        }
        let now = (pos.0, elapsed.as_secs());
        let ending = s
            .duration
            .is_some_and(|d| !d.is_zero() && d.saturating_sub(elapsed) <= Duration::from_secs(2));
        self.near_end = pos.0 + 1 == self.files.len() && ending;
        // A swipe can leave the place by mistake. The bookmark follows when the new track has
        // played for a minute or to its end. Until then the card brings the old place back.
        let by_itself = self
            .ending
            .is_some_and(|end| pos.0 == end + 1 || pos.0 == end && ending);
        let jumped = !by_itself
            && self
                .last
                .is_some_and(|(chapter, seconds)| chapter != pos.0 || now.1 < seconds);
        self.ending = ending.then_some(pos.0);
        if jumped && now.1 < 60 {
            return Ok(());
        }
        let paused = s.state == PlayState::Paused;
        let checkpoint = self
            .saved
            .is_none_or(|(chapter, seconds)| chapter != pos.0 || seconds.abs_diff(now.1) >= 10);
        if checkpoint || (paused && (!self.paused || self.last != Some(now))) {
            self.flush(Some(now))?;
        }
        self.last = Some(now);
        self.paused = paused;
        Ok(())
    }
}

pub async fn watch() -> Result<()> {
    let client = music::client().await?;
    let mut state = Observer::default();
    loop {
        let s = timeout(Duration::from_secs(3), client.command(cmd::Status)).await??;
        if state.version != Some(s.playlist_version) {
            state.finish(false)?;
            let queue = timeout(Duration::from_secs(4), client.command(cmd::Queue)).await??;
            let fields = timeout(Duration::from_secs(3), client.command(cmd::Status)).await??;
            // Do not save an intermediate queue while the player stages a selection.
            if fields.playlist_version != s.playlist_version {
                sleep(Duration::from_millis(300)).await;
                continue;
            }
            let files: Vec<_> = queue.into_iter().map(|q| q.song.url).collect();
            state = Observer {
                version: Some(s.playlist_version),
                ..Observer::default()
            };
            if book(&files) {
                state.last = load(Path::new(STORE), &files);
                state.saved = state.last;
                state.files = files;
            }
        }
        state.observe(&s)?;
        sleep(Duration::from_millis(750)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_restore_exact_audiobook_queue() {
        let dir = std::env::temp_dir().join(format!("tapofon-books-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut files = vec![
            "nas/Audiobooki/A/01.mp3".to_owned(),
            "nas/Audiobooki/A/02.mp3".to_owned(),
        ];
        assert!(!book(&["nas/Music/01.mp3".into()]));
        assert!(book(&["nas/Audiobooks/One.mp3".into()]));
        save(&dir, &files, Some((1, 90))).unwrap();
        assert_eq!(load(&dir, &files), Some((1, 90)));
        files.reverse();
        assert!(load(&dir, &files).is_none());
        files.reverse();
        fs::write(name(&dir, &files), b"broken").unwrap();
        assert!(load(&dir, &files).is_none());
        save(&dir, &files, None).unwrap();
        assert!(load(&dir, &files).is_none());
        fs::remove_dir(dir).unwrap();
    }
}
