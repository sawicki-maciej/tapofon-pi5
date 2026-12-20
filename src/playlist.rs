//! Local UTF-8 playlists. Never hand a playlist URI or a remote stream to MPD.
use crate::music;
use anyhow::{ensure, Context, Result};
use mpd_client::{commands as cmd, filter::Filter, tag::Tag, Client};
use std::process::Command;

const MAX_BYTES: usize = 256 * 1024;
const MAX_ENTRIES: usize = 512;

pub fn is_playlist(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("m3u") || ext.eq_ignore_ascii_case("m3u8"))
}

pub fn read(path: &str) -> Result<Vec<String>> {
    ensure!(music::valid(path), "Invalid playlist location");
    let file = std::path::Path::new("/srv/tapofon").join(path);
    let output = Command::new("timeout")
        .args([
            "-k",
            "1",
            "5",
            "head",
            "-c",
            &(MAX_BYTES + 1).to_string(),
            "--",
        ])
        .arg(file)
        .output()?;
    ensure!(
        output.status.success() && output.stdout.len() <= MAX_BYTES,
        "Unreadable or oversized playlist"
    );
    parse(
        path,
        std::str::from_utf8(&output.stdout).context("Use UTF-8 for playlists")?,
    )
}

fn parse(path: &str, data: &str) -> Result<Vec<String>> {
    let (parent, _) = path
        .rsplit_once('/')
        .context("Missing playlist directory")?;
    let mut tracks = Vec::new();
    for (number, raw) in data.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        ensure!(
            !line.starts_with('/') && !line.contains([':', '\\']) && !is_playlist(line),
            "Use relative media paths on line {}",
            number + 1
        );
        let mut parts: Vec<_> = parent.split('/').collect();
        for part in line.split('/') {
            match part {
                "." => (),
                ".." => {
                    ensure!(
                        parts.len() > 1,
                        "Playlist leaves the share on line {}",
                        number + 1
                    );
                    parts.pop();
                }
                _ => parts.push(part),
            }
        }
        let target = parts.join("/");
        ensure!(
            music::valid(&target) && target.len() <= 4096,
            "Invalid path on line {}",
            number + 1
        );
        ensure!(tracks.len() < MAX_ENTRIES, "Playlist exceeds 512 tracks");
        tracks.push(target);
    }
    ensure!(!tracks.is_empty(), "Empty playlist");
    Ok(tracks)
}

// Verify the whole selection before touching the current queue. A path can
// point at a directory, an unsupported file or a track absent from the index.
pub async fn check(client: &Client, files: &[String]) -> Result<()> {
    for (index, file) in files.iter().enumerate() {
        let songs = client
            .command(cmd::Find::new(Filter::tag(Tag::Other("file".into()), file)))
            .await?;
        ensure!(
            songs.len() == 1 && songs[0].url == *file,
            "Playlist track {} is not in the MPD index",
            index + 1
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const PATH: &str = "nas/Playlists/list.M3U8";
    #[test]
    fn relative_utf8_order_and_repetition() {
        assert!(is_playlist(PATH));
        let list = parse(
            PATH,
            "\u{feff}#EXTM3U\r\n#EXTINF:20,A\r\n../Łódź/02.flac\r\n\n./song 1.mp3\n../Łódź/02.flac",
        )
        .unwrap();
        assert_eq!(
            list,
            [
                "nas/Łódź/02.flac",
                "nas/Playlists/song 1.mp3",
                "nas/Łódź/02.flac"
            ]
        );
    }
    #[test]
    fn reject_unsafe_or_ambiguous_entries() {
        for entry in [
            "",
            "#EXTM3U",
            "http://example.org/song",
            "/music/a.mp3",
            "../../etc/x",
            "C:\\a",
            "foo//song",
            "a\tb",
            "list.M3U",
            "nested.m3u8",
            "../",
        ] {
            assert!(parse(PATH, entry).is_err(), "{entry}");
        }
        assert!(parse(PATH, &"track.mp3\n".repeat(MAX_ENTRIES + 1)).is_err());
    }
}
