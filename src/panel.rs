use crate::music;
use anyhow::{ensure, Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, Instant};

const HEARTBEAT: Duration = Duration::from_millis(850);
const MAX_EVENT: usize = 128;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Knob(i16, bool),
    Swipe(i16),
    Hello,
    Request(String, usize),
}
fn event(line: &[u8]) -> Option<Event> {
    let val: serde_json::Value = serde_json::from_slice(line).ok()?;
    match (
        val.get("step"),
        val.get("click"),
        val.get("swipe"),
        val.get("panel"),
        val.get("cover"),
        val.get("row"),
    ) {
        (Some(step), None, None, None, None, None) => match step.as_i64()? {
            s @ (-1 | 1) => Some(Event::Knob(s as i16, false)),
            _ => None,
        },
        (None, Some(click), None, None, None, None) if click.as_bool()? => {
            Some(Event::Knob(0, true))
        }
        (None, None, Some(swipe), None, None, None) => match swipe.as_i64()? {
            s @ (-1 | 1) => Some(Event::Swipe(s as i16)),
            _ => None,
        },
        (None, None, None, Some(panel), None, None) if panel.as_u64()? == 2 => Some(Event::Hello),
        (None, None, None, None, Some(cover), Some(row)) => {
            let key = cover.as_str()?;
            let first = row.as_u64()?;
            (first < 128
                && key.len() == 8
                && key
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
            .then(|| Event::Request(key.to_owned(), first as usize))
        }
        _ => None,
    }
}

#[derive(Default)]
struct Lines {
    buffer: Vec<u8>,
    overflow: bool,
}
impl Lines {
    fn push(&mut self, byte: u8) -> Option<Event> {
        if byte == b'\n' {
            let command = if self.overflow {
                None
            } else {
                event(&self.buffer)
            };
            self.buffer.clear();
            self.overflow = false;
            return command;
        }
        if self.buffer.len() == MAX_EVENT {
            self.overflow = true;
        } else {
            self.buffer.push(byte);
        }
        None
    }
}

// This process owns serial I/O. Only MPD requests enter Tokio.
pub fn run(runtime: &tokio::runtime::Runtime) -> Result<()> {
    let config = std::fs::read_to_string(format!("{}/panel", music::BASE))?;
    let path = config.trim();
    ensure!(
        (path.starts_with("/dev/serial/by-id/") || path.starts_with("/dev/serial/by-path/"))
            && !path.contains(".."),
        "Use a stable /dev/serial path"
    );
    let mut port = serialport::new(path, 115200)
        .timeout(Duration::from_millis(70))
        .open()
        .context("CrowPanel USB")?;
    let mut reader = BufReader::new(port.try_clone()?);
    let mut lines = Lines::default();
    let mut last: Option<Instant> = None;
    let mut rich = false;
    let mut art = crate::cover::Cache::default();
    // Input from the time without this program waits in the panel. It ends with the first silence,
    // even in the middle of a record.
    let mut fresh = false;
    loop {
        let (mut steps, mut click, mut swipes) = (0i16, false, 0i16);
        let mut request = None;
        match reader.fill_buf() {
            Ok([]) => anyhow::bail!("Panel disconnected"),
            Ok(buf) => {
                let size = buf.len();
                for &b in buf {
                    match lines.push(b) {
                        Some(Event::Knob(..) | Event::Swipe(_)) if !fresh => (),
                        Some(Event::Knob(s, c)) => {
                            steps = steps.saturating_add(s);
                            click ^= c;
                        }
                        Some(Event::Swipe(s)) => swipes = swipes.saturating_add(s),
                        Some(Event::Hello) => {
                            rich = true;
                            last = None;
                        }
                        Some(Event::Request(key, row)) if rich => request = Some((key, row)),
                        _ => (),
                    }
                }
                reader.consume(size);
            }
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                if !fresh {
                    lines = Lines::default();
                    fresh = true;
                }
            }
            Err(e) => return Err(e.into()),
        }
        let input = click || steps != 0 || swipes != 0;
        if input || last.is_none_or(|t| t.elapsed() >= HEARTBEAT) {
            match runtime.block_on(music::panel_command(steps, click, swipes, rich)) {
                Ok(data) => writeln!(port, "{}", data.wire(rich, &mut art))?,
                Err(_) => eprintln!("MPD unavailable. Retrying."),
            }
            last = Some(Instant::now());
        }
        if let Some((key, row)) = request {
            art.reply(&key, row, &mut port)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_fixtures() {
        for line in include_str!("../protocol/event.valid.jsonl").lines() {
            assert!(event(line.as_bytes()).is_some(), "{line}");
        }
        for line in include_str!("../protocol/event.invalid.jsonl").lines() {
            assert!(event(line.as_bytes()).is_none(), "{line}");
        }
        assert_eq!(event(br#"{"click":true}"#), Some(Event::Knob(0, true)));
        assert_eq!(event(br#"{"step":-1}"#), Some(Event::Knob(-1, false)));
        assert_eq!(event(br#"{"swipe":-1}"#), Some(Event::Swipe(-1)));
        assert_eq!(event(br#"{"swipe":1}"#), Some(Event::Swipe(1)));
    }
    #[test]
    fn discard_the_entire_oversized_record() {
        let mut lines = Lines::default();
        let data = format!("{:<128}x\ninvalid\n{{\"step\":1}}\r\n", r#"{"click":true}"#);
        let got: Vec<_> = data.bytes().filter_map(|b| lines.push(b)).collect();
        assert_eq!(got, [Event::Knob(1, false)]);
    }
}
