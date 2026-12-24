use anyhow::{bail, ensure, Context, Result};
use mpd_client::{commands as cmd, responses::PlayState, Client};
use std::{path::Path, process::Command, time::Duration};
use tokio::{
    net::TcpStream,
    time::{sleep, timeout},
};

// Player policy. The USB wire format only carries individual raw detents.
// The knob covers the MPD range up to CAP. The panel shows that as 0-100%.
pub const CAP: u8 = 80;
const STEP_PERCENT: i16 = 2;
const MAX_BATCH: i16 = 10;
pub const BASE: &str = "/var/lib/tapofon-local";
const ADDRESS: &str = "127.0.0.1:6600";
pub fn valid(path: &str) -> bool {
    path.starts_with("nas/")
        && !path.chars().any(char::is_control)
        && !path.contains("://")
        && path.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

pub fn pcm_match(list: &str, mac: &str) -> bool {
    let suffix = format!("/dev_{}/a2dpsrc/sink", mac.replace(':', "_")).to_ascii_lowercase();
    list.lines()
        .any(|s| s.trim().to_ascii_lowercase().ends_with(&suffix))
}
fn ready() -> Result<()> {
    let mac =
        std::fs::read_to_string(format!("{BASE}/speaker")).context("Run tapofon-setup first")?;
    let out = Command::new("timeout")
        .args(["4", "bluealsa-cli", "list-pcms"])
        .output()?;
    ensure!(
        out.status.success() && pcm_match(&String::from_utf8_lossy(&out.stdout), mac.trim()),
        "D12 A2DP unavailable. Check bluealsa-cli list-pcms and tap again"
    );
    Ok(())
}
pub async fn client() -> Result<Client> {
    let (c, _) = Client::connect(
        TcpStream::connect(ADDRESS)
            .await
            .context("MPD on localhost:6600")?,
    )
    .await?;
    Ok(c)
}
pub async fn play(path: &str, fresh: impl Fn() -> bool) -> Result<()> {
    ensure!(
        valid(path),
        "Use a path from mpc listall, e.g. nas/Album/01.flac"
    );
    // Keep mount and BlueALSA probes off the Tokio event loop.
    let full = Path::new("/srv/tapofon").join(path);
    let dir = tokio::task::spawn_blocking(move || -> Result<bool> {
        ready()?;
        let probe = Command::new("timeout")
            .args(["-k", "1", "12", "stat", "-Lc", "%F"])
            .arg(&full)
            .env("LC_ALL", "C")
            .output()?;
        ensure!(probe.status.success(), "NAS or path unavailable");
        Ok(probe.stdout.starts_with(b"directory"))
    })
    .await??;
    let list = if !dir && crate::playlist::is_playlist(path) {
        let selection = path.to_owned();
        Some(tokio::task::spawn_blocking(move || crate::playlist::read(&selection)).await??)
    } else {
        None
    };
    ensure!(fresh(), "Selection expired");
    let result = timeout(Duration::from_secs(12), async {
        let c = client().await?;
        let files = if let Some(tracks) = list {
            crate::playlist::check(&c, &tracks).await?;
            tracks
        } else if dir {
            let prefix = format!("{path}/");
            let mut songs = c
                .command(cmd::ListAllIn::directory(path))
                .await?
                .into_iter()
                .map(|s| s.url)
                .collect::<Vec<_>>();
            ensure!(
                !songs.is_empty() && songs.iter().all(|s| valid(s) && s.starts_with(&prefix)),
                "Empty or invalid album index. Run mpc update --wait nas"
            );
            songs.sort();
            songs
        } else {
            vec![path.to_owned()]
        };
        select(&c, &files, &fresh).await?;
        println!("MPD started playback ({} tracks)", files.len());
        Ok::<(), anyhow::Error>(())
    })
    .await;
    if result.is_err() {
        // A timed-out add can leave staged entries. Never retry old selections.
        let _ = stop().await;
    }
    result.context("MPD response timed out")?
}

async fn select(c: &Client, files: &[String], fresh: &impl Fn() -> bool) -> Result<()> {
    ensure!(!files.is_empty(), "Empty selection");
    let (chapter, second) = crate::books::resume(files).await?;
    let old = c.command(cmd::Queue).await?;
    let mut ids = Vec::new();
    let result = async {
        for song in files {
            ensure!(fresh(), "Superseded selection");
            ids.push(
                c.command(cmd::Add::uri(song))
                    .await
                    .context("Check the MPD index and file name")?,
            );
        }
        let s = c.command(cmd::Status).await?;
        c.command(cmd::SetVolume(s.volume.min(CAP))).await?;
        c.command(cmd::SetRandom(false)).await?;
        c.command(cmd::SetRepeat(false)).await?;
        c.command(cmd::SetSingle(cmd::SingleMode::Disabled)).await?;
        c.command(cmd::SetConsume(false)).await?;
        tokio::task::spawn_blocking(ready).await??;
        ensure!(fresh(), "Superseded selection");
        let selected = *ids.get(chapter).context("Missing selected track")?;
        if second > 0 {
            // seekid selects and starts the chapter at the desired time without
            // a burst of audio at the beginning of the file.
            c.command(cmd::SeekTo(selected.into(), Duration::from_secs(second)))
                .await?;
            if c.command(cmd::Status).await?.state == PlayState::Paused {
                c.command(cmd::SetPause(false)).await?;
            }
        } else {
            c.command(cmd::Play::song(selected)).await?;
        }
        Ok::<(), anyhow::Error>(())
    }
    .await;
    if let Err(e) = result {
        for id in ids {
            let _ = c.command(cmd::Delete::id(id)).await;
        }
        return Err(e);
    }
    // In one go, so that no swipe starts an old track in between.
    let old: Vec<_> = old.iter().map(|song| cmd::Delete::id(song.id)).collect();
    c.command_list(old).await?;
    sleep(Duration::from_millis(650)).await;
    let s = c.command(cmd::Status).await?;
    if let Some(msg) = s.error {
        bail!("MPD: {msg}")
    }
    ensure!(
        s.state == PlayState::Playing,
        "MPD did not begin playback. Check mpc status"
    );
    Ok(())
}

pub async fn stop() -> Result<()> {
    timeout(Duration::from_secs(3), async {
        let c = client().await?;
        c.command(cmd::Stop).await?;
        c.command(cmd::ClearQueue).await?;
        Ok::<(), anyhow::Error>(())
    })
    .await?
}

pub fn display_text(s: &str) -> String {
    s.chars()
        .take(70)
        .map(|c| match c {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ż' | 'ź' => 'z',
            'Ą' => 'A',
            'Ć' => 'C',
            'Ę' => 'E',
            'Ł' => 'L',
            'Ń' => 'N',
            'Ó' => 'O',
            'Ś' => 'S',
            'Ż' | 'Ź' => 'Z',
            '–' | '—' => '-',
            c if c.is_ascii_graphic() => c,
            _ => ' ',
        })
        .collect()
}
pub fn delta(vol: u8, step: i16) -> u8 {
    (vol as i16 + step.clamp(-MAX_BATCH, MAX_BATCH) * STEP_PERCENT).clamp(0, CAP as i16) as u8
}
/// The volume as a share of the knob range. A direct MPD client can exceed the cap.
fn shown(volume: u8) -> u8 {
    let (volume, cap) = (u16::from(volume.min(CAP)), u16::from(CAP));
    ((volume * 100 + cap / 2) / cap) as u8
}
/// The queue position after a swipe. The tracks follow the finger: from the right (-1) comes the
/// next one, from the left the previous one. Before the first track is its beginning, and after
/// the last one there is nothing, so it plays on.
fn swiped(current: usize, count: usize, swipe: i16) -> Option<usize> {
    let last = count.checked_sub(1)?;
    let tracks = usize::from(swipe.unsigned_abs());
    match swipe {
        1.. => Some(current.saturating_sub(tracks)),
        0 => None,
        _ => (current < last).then(|| current.saturating_add(tracks).min(last)),
    }
}
pub struct Display {
    status: serde_json::Value,
    track: Option<String>,
}
impl Display {
    pub fn wire(mut self, rich: bool, cache: &mut crate::cover::Cache) -> String {
        if rich {
            self.status["art"] = cache.select(self.track.as_deref()).into();
        }
        self.status.to_string()
    }
}
fn label(s: &str) -> String {
    s.chars()
        .take(70)
        .map(|c| match c {
            '–' | '—' => '-',
            c if c.is_ascii_graphic() || "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ".contains(c) => c,
            _ => ' ',
        })
        .collect()
}
fn seconds(d: Option<Duration>) -> u32 {
    d.map_or(0, |v| v.as_secs().min(u32::MAX.into()) as u32)
}
pub async fn panel_command(step: i16, click: bool, swipe: i16, rich: bool) -> Result<Display> {
    timeout(Duration::from_secs(2), async {
        let c = client().await?;
        let mut s = c.command(cmd::Status).await?;
        if step != 0 { c.command(cmd::SetVolume(delta(s.volume, step))).await?; }
        if click && s.state != PlayState::Stopped {
            c.command(cmd::SetPause(s.state == PlayState::Playing)).await?;
        }
        let playing = s.current_song.filter(|_| swipe != 0 && s.state != PlayState::Stopped);
        if let Some((_, id)) = playing {
            // By its id, because the positions change while a card replaces the old tracks.
            let queue = c.command(cmd::Queue).await?;
            let at = queue.iter().position(|track| track.id == id);
            let to = at.and_then(|at| swiped(at, queue.len(), swipe)).and_then(|to| queue.get(to));
            if let Some(track) = to { c.command(cmd::Play::song(track.id)).await?; }
        }
        if click || step != 0 || swipe != 0 { s = c.command(cmd::Status).await?; }
        let state = match s.state {
            PlayState::Playing => "play",
            PlayState::Paused => "pause",
            _ => "stop",
        };
        let row=c.command(cmd::CurrentSong).await?;
        let song=row.as_ref().map(|r|&r.song);
        let title=song.map_or("",|t|t.title().filter(|x|!x.trim().is_empty())
            .unwrap_or_else(||t.url.rsplit('/').next().unwrap_or_default()));
        if !rich {
            return Ok::<_,anyhow::Error>(Display{
                status:snapshot(state,shown(s.volume),&display_text(title)),track:None});
        }
        let artist=song.and_then(|t|t.artists().first().or_else(||t.album_artists().first()))
            .map_or("",String::as_str);
        let status=serde_json::json!({
            "v":2,"state":state,"volume":shown(s.volume),
            "title":label(title),"artist":label(artist),
            "album":label(song.and_then(|t|t.album()).unwrap_or("")),
            "elapsed":seconds(s.elapsed),"duration":seconds(s.duration.or_else(||song.and_then(|t|t.duration))),
            "track":row.as_ref().map_or(0,|r|r.position.0+1),
            "count":s.playlist_length,
        });
        let track=song.filter(|t|s.state!=PlayState::Stopped && valid(&t.url)).map(|t|t.url.clone());
        Ok(Display{status,track})
    }).await?
}
fn snapshot(state: &str, volume: u8, title: &str) -> serde_json::Value {
    serde_json::json!({"state":state,"volume":volume,"title":title})
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_snapshots_match_panel_commit() {
        for line in include_str!("../protocol/status.valid.jsonl").lines() {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let text = v["title"].as_str().unwrap();
            let state = v["state"].as_str().unwrap();
            let volume = v["volume"].as_u64().unwrap() as u8;
            if v["v"] == 2 {
                for key in ["title", "artist", "album"] {
                    let value = v[key].as_str().unwrap();
                    assert_eq!(label(value), value);
                }
                continue;
            }
            let data = snapshot(state, volume, &display_text(text)).to_string();
            assert!(data.len() <= 383);
            let actual: serde_json::Value = serde_json::from_str(&data).unwrap();
            for key in ["state", "title", "volume"] {
                assert_eq!(actual[key], v[key]);
            }
        }
        assert_eq!(display_text(&"x".repeat(200)).len(), 70);
    }
    #[test]
    fn paths() {
        assert!(valid("nas/Żółć/01 - Koncert.flac"));
        for bad in [
            "nas/",
            "/nas/a",
            "nas//x",
            "nas/../x",
            "nas/a\nb",
            "http://x",
            "nas/http://x",
        ] {
            assert!(!valid(bad));
        }
    }
    #[test]
    fn matching() {
        let path = "/org/bluealsa/hci0/dev_00_00_5E_00_53_01/a2dpsrc/sink";
        assert!(pcm_match(path, "00:00:5E:00:53:01"));
        assert!(!pcm_match(path, "00:00:5E:00:53:02"));
        assert!(!pcm_match(
            &path.replace("a2dpsrc", "a2dpsnk"),
            "00:00:5E:00:53:01"
        ));
    }
    #[test]
    fn clamp() {
        assert_eq!(delta(0, -1), 0);
        assert_eq!(delta(79, 1), 80);
        assert_eq!(delta(80, 1), 80);
        assert_eq!(delta(28, -2), 24);
        assert_eq!(delta(25, i16::MAX), 45);
        assert_eq!(delta(25, i16::MIN), 5);
        assert_eq!(display_text("Łódź – Zażółć"), "Lodz - Zazolc");
    }
    #[test]
    fn a_swipe_moves_through_the_queue_and_stays_in_it() {
        assert_eq!(swiped(0, 3, -1), Some(1));
        assert_eq!(swiped(2, 3, 1), Some(1));
        // The first track starts again, the last one plays on.
        assert_eq!(swiped(0, 3, 1), Some(0));
        assert_eq!(swiped(2, 3, -1), None);
        assert_eq!(swiped(0, 1, 1), Some(0));
        assert_eq!(swiped(0, 1, -1), None);
        // Several swipes before the next answer of the player.
        assert_eq!(swiped(4, 9, -3), Some(7));
        assert_eq!(swiped(4, 9, 3), Some(1));
        assert_eq!(swiped(4, 9, i16::MIN), Some(8));
        assert_eq!(swiped(4, 9, i16::MAX), Some(0));
        assert_eq!(swiped(4, 9, 0), None);
        assert_eq!(swiped(0, 0, -1), None);
        assert_eq!(swiped(0, 0, 1), None);
    }
    #[test]
    fn the_panel_shows_the_knob_range() {
        assert_eq!([0, 2, 40, 79, 80].map(shown), [0, 3, 50, 99, 100]);
        // A direct MPD client went above the cap.
        assert_eq!([81, 100, u8::MAX].map(shown), [100; 3]);
        // Every detent moves the number, except beyond the ends.
        assert!((0..CAP).all(|v| shown(delta(v, 1)) > shown(v)));
        assert!((1..=CAP).all(|v| shown(delta(v, -1)) < shown(v)));
    }
}
