//! Decode on a single worker. Never expose a NAS path on the serial link.
use crate::music;
use std::{
    io::{self, Read, Write},
    path::Path,
    process::{Child, ChildStdout, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const SIDE: usize = 128;
const ROW_BYTES: usize = SIDE * 2;
const BATCH: usize = 4;
const PIXEL_BYTES: usize = SIDE * ROW_BYTES;
// For one attempt, cover.jpg and track together.
const LIMIT: Duration = Duration::from_secs(10);
// How long a stopped attempt or a finished decoder may go unnoticed.
const POLL: Duration = Duration::from_millis(20);

// EIO, EAGAIN, EBUSY, ENODEV from a failed automount, EREMCHG from a share that
// the server took away, the network errors from ENETDOWN to EHOSTUNREACH, ESTALE
// and EREMOTEIO. The file itself may be fine.
fn no_answer(errno: i32) -> bool {
    matches!(errno, 5 | 11 | 16 | 19 | 78 | 100..=113 | 116 | 121)
}

struct Attempt {
    end: Instant,
    stop: Arc<AtomicBool>,
}
impl Attempt {
    fn over(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || Instant::now() >= self.end
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Decoded {
    Pixels(Vec<u8>),
    Unusable,
    NoAnswer,
}

fn outcome(code: Option<i32>, pixels: Vec<u8>) -> Decoded {
    match code {
        // With -xerror, ffmpeg exits with the negated errno of a failed read.
        // In the tag of a track it only reports invalid data or no picture.
        Some(code) if no_answer(256 - code) => Decoded::NoAnswer,
        _ if pixels.len() == PIXEL_BYTES => Decoded::Pixels(pixels),
        _ => Decoded::Unusable,
    }
}
fn read(pipe: ChildStdout, attempt: &Attempt) -> Option<Vec<u8>> {
    // The thread leaves when the decoder is gone.
    let (send, pixels) = mpsc::channel();
    thread::Builder::new()
        .name("pixels".into())
        .spawn(move || {
            let mut data = Vec::with_capacity(PIXEL_BYTES);
            let _ = pipe.take(PIXEL_BYTES as u64).read_to_end(&mut data);
            let _ = send.send(data);
        })
        .ok()?;
    loop {
        match pixels.recv_timeout(POLL) {
            Err(RecvTimeoutError::Timeout) if !attempt.over() => (),
            answer => return answer.ok(),
        }
    }
}
fn ended(child: &mut Child, attempt: &Attempt) -> Option<ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(None) if !attempt.over() => thread::sleep(POLL),
            status => return status.ok().flatten(),
        }
    }
}
fn run(decoder: &mut Command, track: bool, attempt: &Attempt) -> Decoded {
    let decoder = decoder.stdin(Stdio::null()).stdout(Stdio::piped());
    let Ok(mut child) = decoder.stderr(Stdio::null()).spawn() else {
        return Decoded::NoAnswer;
    };
    let result = match child.stdout.take().and_then(|pipe| read(pipe, attempt)) {
        // ffmpeg would now read the whole track. Leave the link to the music.
        Some(pixels) if track && pixels.len() == PIXEL_BYTES => Decoded::Pixels(pixels),
        // Only the exit code tells whether a cover.jpg was read completely.
        Some(pixels) => ended(&mut child, attempt)
            .map_or(Decoded::NoAnswer, |status| outcome(status.code(), pixels)),
        None => Decoded::NoAnswer,
    };
    let _ = child.kill();
    // Only a share that hangs in the kernel can delay this. Another decoder would hang too.
    let _ = child.wait();
    result
}
fn decode(source: &Path, demuxer: &str, attempt: &Attempt) -> Decoded {
    if attempt.over() {
        return Decoded::NoAnswer;
    }
    // Limit both decoder time and its output. Force a local demuxer rather
    // than probing a text file as a playlist. Never follow network protocols.
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg
        .args([
            "-nostdin",
            "-v",
            "error",
            "-xerror",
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
        ]);
    run(&mut ffmpeg, demuxer != "mjpeg", attempt)
}

enum Found {
    // The cover.jpg beside a track serves every track of its folder.
    Folder(Image),
    Track(Image),
    Nothing,
    NoAnswer,
}
fn thumbnail(track: &str, attempt: &Attempt) -> Found {
    if !music::valid(track) {
        return Found::Nothing;
    }
    let audio = Path::new("/srv/tapofon").join(track);
    let cover = decode(&audio.with_file_name("cover.jpg"), "mjpeg", attempt);
    if let Decoded::Pixels(pixels) = cover {
        return Found::Folder(Image::new(pixels));
    }
    let extension = audio.extension().and_then(|e| e.to_str());
    let picture = match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("mp3") => decode(&audio, "mp3", attempt),
        Some("flac") => decode(&audio, "flac", attempt),
        _ => Decoded::Unusable,
    };
    match picture {
        Decoded::Pixels(pixels) => Found::Track(Image::new(pixels)),
        // Final, unless the share failed. A failure in the tag of a track goes unnoticed.
        Decoded::Unusable if cover == Decoded::Unusable => Found::Nothing,
        _ => Found::NoAnswer,
    }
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

fn folder(track: &str) -> &str {
    track.rsplit_once('/').map_or("", |(folder, _)| folder)
}

// What is known about the cover of the selected track. No clock, no I/O.
#[derive(Default)]
struct Selection {
    track: Option<String>,
    image: Option<Image>,
    shared: bool,
    settled: bool,
    misses: u32,
    retry: Option<Instant>,
}
impl Selection {
    fn change(&mut self, track: Option<&str>) {
        if self.track.as_deref() == track {
            return;
        }
        let last = std::mem::take(self);
        self.track = track.map(str::to_owned);
        // Reading the same file again at every change of the track would take the
        // cover away while MPD fills its buffer from the same share.
        if last.shared && last.track.as_deref().map(folder) == track.map(folder) {
            self.image = last.image;
            self.shared = true;
            self.settled = true;
        }
    }
    fn wanted(&self, now: Instant) -> Option<&str> {
        self.track
            .as_deref()
            .filter(|_| !self.settled && self.retry.is_none_or(|time| now >= time))
    }
    fn found(&mut self, key: &str, result: Found, now: Instant) {
        let Some(track) = self.track.as_deref().filter(|_| !self.settled) else {
            return;
        };
        let same = track == key;
        if !same && folder(track) != folder(key) {
            return;
        }
        match result {
            Found::Folder(image) => {
                self.image = Some(image);
                self.shared = true;
                self.settled = true;
            }
            Found::Track(image) if same => {
                self.image = Some(image);
                self.settled = true;
            }
            Found::Nothing if same => self.settled = true,
            Found::NoAnswer if same => {
                self.misses = self.misses.saturating_add(1);
                self.retry = Some(now + Duration::from_secs(1 << self.misses.min(5)));
            }
            // Only a cover.jpg says something about the next track.
            Found::Track(_) | Found::Nothing | Found::NoAnswer => (),
        }
    }
}

struct Job {
    track: String,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Found>,
}
impl Job {
    fn start(track: &str, now: Instant) -> Option<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let attempt = Attempt {
            end: now + LIMIT,
            stop: Arc::clone(&stop),
        };
        let key = track.to_owned();
        let thread = thread::Builder::new()
            .name("cover".into())
            .spawn(move || thumbnail(&key, &attempt))
            .ok()?;
        Some(Self {
            track: track.to_owned(),
            stop,
            thread,
        })
    }
}

#[derive(Default)]
pub struct Cache {
    job: Option<Job>,
    selection: Selection,
}
impl Cache {
    pub fn select(&mut self, track: Option<&str>) -> &str {
        let now = Instant::now();
        self.selection.change(track);
        if let Some(job) = &self.job {
            // Nobody needs this answer any more. Leave the link to the new album.
            if track.map(folder) != Some(folder(&job.track)) {
                job.stop.store(true, Ordering::Relaxed);
            }
        }
        if let Some(job) = self.job.take_if(|job| job.thread.is_finished()) {
            let stopped = job.stop.load(Ordering::Relaxed);
            if let Some(result) = job.thread.join().ok().filter(|_| !stopped) {
                let misses = self.selection.misses;
                self.selection.found(&job.track, result, now);
                if misses == 0 && self.selection.misses == 1 {
                    eprintln!("No answer for the cover. Trying again.");
                }
            }
        }
        if let Some(track) = self.selection.wanted(now).filter(|_| self.job.is_none()) {
            self.job = Job::start(track, now);
        }
        let image = self.selection.image.as_ref();
        image.map_or("", |image| image.id.as_str())
    }
    pub fn reply(&self, id: &str, first: usize, port: &mut impl Write) -> io::Result<()> {
        if let Some(image) = &self.selection.image {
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

    fn image(color: u8) -> Image {
        Image::new(vec![color; PIXEL_BYTES])
    }
    fn shown(s: &Selection) -> Option<u8> {
        s.image.as_ref().map(|image| image.pixels[0])
    }

    #[test]
    fn exit_codes_of_ffmpeg() {
        let full = vec![0; PIXEL_BYTES];
        // No such file, invalid data, no picture in the track, a crash.
        for code in [Some(0), Some(254), Some(183), Some(69), Some(234), None] {
            assert_eq!(outcome(code, vec![0; 10]), Decoded::Unusable);
            assert_eq!(outcome(code, full.clone()), Decoded::Pixels(full.clone()));
        }
        // A picture is damaged if the share failed while it was read.
        for code in [
            251, 245, 240, 237, 178, 156, 155, 153, 152, 149, 146, 145, 144, 143, 140, 135,
        ] {
            assert_eq!(outcome(Some(code), full.clone()), Decoded::NoAnswer);
        }
    }
    #[test]
    fn the_decoder_stops_with_the_picture_or_at_the_limit() {
        let sh = |script: &str, track, limit| {
            let start = Instant::now();
            let attempt = Attempt {
                end: start + limit,
                stop: Arc::default(),
            };
            let result = run(Command::new("sh").args(["-c", script]), track, &attempt);
            assert!(start.elapsed() < LIMIT / 2, "{script}");
            result
        };
        let full = Decoded::Pixels(vec![0; PIXEL_BYTES]);
        let more = "head -c 32768 /dev/zero; exec sleep 30";
        let short = Duration::from_millis(300);
        assert_eq!(sh(more, true, LIMIT), full);
        assert_eq!(sh(more, false, short), Decoded::NoAnswer);
        assert_eq!(sh("exec sleep 30", true, short), Decoded::NoAnswer);
        assert_eq!(sh("head -c 32768 /dev/zero", false, LIMIT), full);
        assert_eq!(sh("head -c 100 /dev/zero", true, LIMIT), Decoded::Unusable);
        for track in [true, false] {
            assert_eq!(sh("exit 251", track, LIMIT), Decoded::NoAnswer);
            assert_eq!(sh("kill -SEGV $$", track, LIMIT), Decoded::Unusable);
        }
        let start = Instant::now();
        let attempt = Attempt {
            end: start + LIMIT,
            stop: Arc::default(),
        };
        let mut missing = Command::new("/nonexistent/ffmpeg");
        assert_eq!(run(&mut missing, true, &attempt), Decoded::NoAnswer);
        // Another album was selected.
        thread::scope(|scope| {
            for script in ["exec sleep 30", "head -c 32768 /dev/zero; exec sleep 30"] {
                let mut decoder = Command::new("sh");
                decoder.args(["-c", script]);
                let attempt = &attempt;
                scope.spawn(move || {
                    assert_eq!(run(&mut decoder, false, attempt), Decoded::NoAnswer)
                });
            }
            thread::sleep(short);
            attempt.stop.store(true, Ordering::Relaxed);
        });
        assert!(start.elapsed() < LIMIT / 2);
    }
    #[test]
    fn one_cover_file_serves_its_folder() {
        let now = Instant::now();
        let mut s = Selection::default();
        assert_eq!(s.wanted(now), None);
        s.change(Some("nas/A/01.flac"));
        assert_eq!(s.wanted(now), Some("nas/A/01.flac"));
        // The answer arrives after the next track began.
        s.change(Some("nas/A/02.flac"));
        s.found("nas/A/01.flac", Found::Folder(image(1)), now);
        assert_eq!((shown(&s), s.wanted(now)), (Some(1), None));
        for next in ["nas/A/03.flac", "nas/A/04.flac"] {
            s.change(Some(next));
            assert_eq!((shown(&s), s.wanted(now)), (Some(1), None));
        }
        for other in ["nas/A/CD 2/01.flac", "nas/B/01.flac"] {
            s.change(Some(other));
            assert_eq!((shown(&s), s.wanted(now)), (None, Some(other)));
            // A late answer for another folder is not the cover of this one.
            s.found("nas/A/03.flac", Found::Folder(image(1)), now);
            assert_eq!((shown(&s), s.wanted(now)), (None, Some(other)));
            s.found(other, Found::Folder(image(2)), now);
            assert_eq!((shown(&s), s.wanted(now)), (Some(2), None));
        }
        s.change(None);
        assert_eq!((shown(&s), s.wanted(now)), (None, None));
    }
    #[test]
    fn an_embedded_picture_serves_one_track() {
        let now = Instant::now();
        let mut s = Selection::default();
        s.change(Some("nas/A/01.mp3"));
        s.found("nas/A/01.mp3", Found::Track(image(1)), now);
        assert_eq!((shown(&s), s.wanted(now)), (Some(1), None));
        s.change(Some("nas/A/02.mp3"));
        assert_eq!((shown(&s), s.wanted(now)), (None, Some("nas/A/02.mp3")));
        for late in [Found::Track(image(1)), Found::Nothing] {
            s.found("nas/A/01.mp3", late, now);
            assert_eq!((shown(&s), s.wanted(now)), (None, Some("nas/A/02.mp3")));
        }
    }
    #[test]
    fn only_a_missing_answer_is_asked_for_again() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut s = Selection::default();
        s.change(Some("nas/A/01.flac"));
        let mut time = 0;
        for pause in [2, 4, 8, 16, 32, 32, 32] {
            s.found("nas/A/01.flac", Found::NoAnswer, at(time));
            assert_eq!(s.wanted(at(time + pause - 1)), None);
            time += pause;
            assert_eq!(s.wanted(at(time)), Some("nas/A/01.flac"));
        }
        // The next track starts without the pause, also if the answer comes late.
        s.found("nas/A/01.flac", Found::NoAnswer, at(time));
        s.change(Some("nas/A/02.flac"));
        assert_eq!(s.wanted(at(time)), Some("nas/A/02.flac"));
        s.found("nas/A/01.flac", Found::NoAnswer, at(time));
        assert_eq!(s.wanted(at(time)), Some("nas/A/02.flac"));
        s.found("nas/A/02.flac", Found::Nothing, at(time));
        assert_eq!(s.wanted(at(time + 1000)), None);
    }
    #[test]
    fn another_folder_stops_the_attempt() {
        let (first, second) = (Some("nas/A/01.flac"), Some("nas/A/02.flac"));
        for (between, stopped) in [(second, false), (Some("nas/B/01.flac"), true), (None, true)] {
            let mut cache = Cache::default();
            cache.selection.change(first);
            let (end, hang) = mpsc::channel::<()>();
            cache.job = Some(Job {
                track: "nas/A/01.flac".into(),
                stop: Arc::default(),
                thread: thread::spawn(move || {
                    let _ = hang.recv();
                    Found::NoAnswer
                }),
            });
            cache.select(between);
            // One decoder at a time, also after a quick change back.
            cache.select(first);
            let job = cache.job.as_ref().unwrap();
            assert_eq!(job.stop.load(Ordering::Relaxed), stopped);
            drop(end);
            while !cache.job.as_ref().unwrap().thread.is_finished() {
                thread::sleep(POLL);
            }
            // The answer of a stopped attempt says nothing about the share.
            cache.select(first);
            assert_eq!(cache.selection.misses, u32::from(!stopped));
            assert_eq!(cache.job.is_some(), stopped);
        }
    }
}
