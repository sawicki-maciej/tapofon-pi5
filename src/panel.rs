use crate::music;
use anyhow::{ensure, Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, Instant};

const HEARTBEAT: Duration = Duration::from_millis(850);
const MAX_EVENT: usize = 128;

fn event(line: &[u8]) -> Option<(i16, bool)> {
    let val: serde_json::Value = serde_json::from_slice(line).ok()?;
    match (val.get("step"), val.get("click")) {
        (Some(step), None) => match step.as_i64()? {
            s @ (-1 | 1) => Some((s as i16, false)),
            _ => None,
        },
        (None, Some(click)) if click.as_bool()? => Some((0, true)),
        _ => None,
    }
}

#[derive(Default)]
struct Lines {
    buffer: Vec<u8>,
    overflow: bool,
}
impl Lines {
    fn push(&mut self, byte: u8) -> Option<(i16, bool)> {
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
    loop {
        let (mut steps, mut click) = (0i16, false);
        match reader.fill_buf() {
            Ok([]) => anyhow::bail!("Panel disconnected"),
            Ok(buf) => {
                let size = buf.len();
                for &b in buf {
                    if let Some((s, c)) = lines.push(b) {
                        steps = steps.saturating_add(s);
                        click ^= c;
                    }
                }
                reader.consume(size);
            }
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => (),
            Err(e) => return Err(e.into()),
        }
        if click || steps != 0 || last.is_none_or(|t| t.elapsed() >= HEARTBEAT) {
            match runtime.block_on(music::panel_command(steps, click)) {
                Ok(data) => writeln!(port, "{data}")?,
                Err(_) => eprintln!("MPD unavailable. Retrying."),
            }
            last = Some(Instant::now());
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
        assert_eq!(event(br#"{"click":true}"#), Some((0, true)));
        assert_eq!(event(br#"{"step":-1}"#), Some((-1, false)));
    }
    #[test]
    fn discard_the_entire_oversized_record() {
        let mut lines = Lines::default();
        let data = format!("{:<128}x\ninvalid\n{{\"step\":1}}\r\n", r#"{"click":true}"#);
        let got: Vec<_> = data.bytes().filter_map(|b| lines.push(b)).collect();
        assert_eq!(got, [(1, false)]);
    }
}
