//! Decode on a single worker. Never expose a NAS path on the serial link.
use crate::music;
use std::{
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    thread::{self, JoinHandle},
};

const SIDE: usize = 128;
const ROW_BYTES: usize = SIDE * 2;
const BATCH: usize = 4;
const PIXEL_BYTES: usize = SIDE * ROW_BYTES;

fn decode(source: &Path, demuxer: &str) -> Option<Vec<u8>> {
    // Limit both decoder time and its output. Force a local demuxer rather
    // than probing a text file as a playlist. Never follow network protocols.
    let output = Command::new("timeout")
        .args([
            "-k",
            "1",
            "5",
            "ffmpeg",
            "-nostdin",
            "-v",
            "error",
            "-max_alloc",
            "67108864",
            "-protocol_whitelist",
            "file",
            "-threads",
            "1",
            "-f",
            demuxer,
            "-i",
        ])
        .arg(source)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-filter_threads",
            "1",
            "-vf",
            "scale=128:128:force_original_aspect_ratio=increase,crop=128:128",
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb565be",
            "pipe:1",
        ])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    (output.status.success() && output.stdout.len() == PIXEL_BYTES).then_some(output.stdout)
}
fn thumbnail(track: &str) -> Option<Image> {
    if !music::valid(track) {
        return None;
    }
    let audio = Path::new("/srv/tapofon").join(track);
    let sibling = audio.with_file_name("cover.jpg");
    let pixels = decode(&sibling, "mjpeg").or_else(|| {
        let demuxer = match audio.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp3" => "mp3",
            "flac" => "flac",
            _ => return None,
        };
        decode(&audio, demuxer)
    })?;
    Some(Image::new(pixels))
}

struct Image {
    id: String,
    pixels: Vec<u8>,
}
impl Image {
    fn new(pixels: Vec<u8>) -> Self {
        let mut crc = u32::MAX;
        for byte in &pixels {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb88320
                } else {
                    crc >> 1
                };
            }
        }
        Self {
            id: format!("{:08x}", !crc),
            pixels,
        }
    }
    fn send(&self, first: usize, port: &mut impl Write) -> io::Result<()> {
        use std::fmt::Write as _;
        let mut line = String::with_capacity(560);
        for (row, data) in self
            .pixels
            .as_chunks::<ROW_BYTES>()
            .0
            .iter()
            .enumerate()
            .skip(first)
            .take(BATCH)
        {
            line.clear();
            for byte in data {
                let _ = write!(line, "{byte:02x}");
            }
            writeln!(
                port,
                "{{\"cover\":\"{}\",\"row\":{},\"rgb\":\"{}\"}}",
                self.id, row, line
            )?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Cache {
    job: Option<JoinHandle<(String, Option<Image>)>>,
    track: Option<String>,
    image: Option<Image>,
}
impl Cache {
    pub fn select(&mut self, track: Option<&str>) -> &str {
        if self.job.as_ref().is_some_and(JoinHandle::is_finished) {
            if let Some(Ok((key, image))) = self.job.take().map(JoinHandle::join) {
                if Some(key.as_str()) == track {
                    self.track = Some(key);
                    self.image = image;
                }
            }
        }
        if self.track.as_deref() != track {
            self.track = None;
            self.image = None;
            if let Some(track) = track.filter(|_| self.job.is_none()) {
                let key = track.to_owned();
                self.job = thread::Builder::new()
                    .name("cover".into())
                    .spawn(move || {
                        let image = thumbnail(&key);
                        (key, image)
                    })
                    .ok();
            }
        }
        self.image.as_ref().map_or("", |image| image.id.as_str())
    }
    pub fn reply(&self, id: &str, first: usize, port: &mut impl Write) -> io::Result<()> {
        if let Some(image) = &self.image {
            if image.id == id {
                image.send(first, port)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wire_rows_match_firmware_crc_and_bounds() {
        let image = Image::new([0xf8, 0, 7, 0xe0, 0, 0x1f, 0xff, 0xff].repeat(4096));
        assert_eq!(image.id, "3d57817c");
        let mut buf = Vec::new();
        image.send(0, &mut buf).unwrap();
        let data = String::from_utf8(buf).unwrap();
        assert_eq!(data.lines().count(), 4);
        assert_eq!(
            data.lines().next().unwrap(),
            include_str!("../protocol/row.valid.jsonl")
                .trim()
                .replace("1234abcd", "3d57817c")
        );
        let mut tail = Vec::new();
        image.send(127, &mut tail).unwrap();
        assert_eq!(tail.iter().filter(|&&b| b == b'\n').count(), 1);
    }
}
