//! PN532 normal frames over SPI, ISO 14443A polling only. No tag writes.
//! See NXP UM0701-02 §§6–7 and Adafruit_CircuitPython_PN532/spi.py.
use anyhow::{bail, ensure, Context, Result};
use spidev::{SpiModeFlags, Spidev, SpidevOptions, SpidevTransfer};
use std::fs::File;
use std::thread::sleep;
use std::time::{Duration, Instant};

const ACK: &[u8] = &[0, 0, 255, 0, 255, 0];
const WAIT: Duration = Duration::from_secs(2);

fn frame(code: u8, data: &[u8]) -> Vec<u8> {
    let len = (data.len() + 2) as u8;
    let mut v = vec![0, 0, 255, len, len.wrapping_neg(), 0xd4, code];
    v.extend(data);
    v.push(
        v[5..]
            .iter()
            .copied()
            .fold(0u8, u8::wrapping_add)
            .wrapping_neg(),
    );
    v.push(0);
    v
}

fn parse(code: u8, b: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        b.starts_with(&[0, 0, 255]) && b.len() >= 9,
        "Missing PN532 frame"
    );
    let n = usize::from(b[3]);
    ensure!(
        (2..=254).contains(&n) && b[3].wrapping_add(b[4]) == 0 && b.len() >= 7 + n,
        "Invalid frame length"
    );
    ensure!(
        b[5] == 0xd5 && b[6] == code.wrapping_add(1),
        "Response to a different command"
    );
    ensure!(
        b[5..=5 + n].iter().copied().fold(0u8, u8::wrapping_add) == 0 && b[6 + n] == 0,
        "Invalid checksum or postamble"
    );
    Ok(b[7..5 + n].to_vec())
}

fn uid(p: &[u8]) -> Result<Option<String>> {
    if p.first() == Some(&0) {
        return Ok(None);
    }
    ensure!(
        p.len() >= 6 && p[0] == 1,
        "Invalid InListPassiveTarget response"
    );
    let n = p[5] as usize;
    ensure!(
        matches!(n, 4 | 7 | 10) && p.len() >= 6 + n,
        "Truncated or unsupported UID"
    );
    Ok(Some(
        p[6..6 + n].iter().map(|b| format!("{b:02X}")).collect(),
    ))
}

fn reverse_wire_bits(data: &mut [u8]) {
    for byte in data {
        *byte = byte.reverse_bits();
    }
}

pub struct Reader {
    bus: Spidev,
    _lock: File,
}
impl Reader {
    pub fn open() -> Result<Self> {
        let path = "/dev/spidev0.0";
        let lock = File::open(path).context("Missing spidev0.0 or spi group access")?;
        lock.try_lock()
            .context("SPI busy. Stop the tapofon service before scanning")?;
        let mut bus = Spidev::open(path)?;
        bus.configure(
            &SpidevOptions::new()
                .bits_per_word(8)
                .max_speed_hz(500_000)
                .mode(SpiModeFlags::SPI_MODE_0)
                .build(),
        )?;
        let mut r = Self { bus, _lock: lock };
        // Drive CS low for 10 ms after the wake-up byte.
        let mut wake = SpidevTransfer::write(&[0u8]);
        wake.delay_usecs = 10_000;
        r.bus.transfer(&mut wake)?;
        sleep(Duration::from_millis(20));
        r.command(0x14, &[1, 0x14, 0])
            .context("SAMConfiguration failed. Check SPI, CS on GPIO5 and 3.3 V power")?;
        let version = r.command(2, &[])?;
        ensure!(
            version.len() == 4 && version[0] == 0x32,
            "Unknown chip: {version:02X?}"
        );
        eprintln!("PN532 firmware {}.{}", version[1], version[2]);
        // One passive activation attempt per request: empty field yields NbTg=0.
        r.command(0x32, &[0x05, 0xff, 0x01, 0x00])?;
        Ok(r)
    }
    fn exchange(&mut self, mut tx: Vec<u8>) -> Result<Vec<u8>> {
        // PN532 speaks LSB first. Keep the kernel in native MSB mode.
        reverse_wire_bits(&mut tx);
        let mut rx = vec![0u8; tx.len()];
        self.bus
            .transfer(&mut SpidevTransfer::read_write(&tx, &mut rx))?;
        reverse_wire_bits(&mut rx);
        Ok(rx.into_iter().skip(1).collect())
    }
    fn read_ready(&mut self, len: usize) -> Result<Vec<u8>> {
        let start = Instant::now();
        while start.elapsed() < WAIT {
            sleep(Duration::from_millis(5));
            if self.exchange(vec![2, 0])?.first() == Some(&1) {
                let mut tx = vec![0; len + 1];
                tx[0] = 3;
                return self.exchange(tx);
            }
        }
        bail!("PN532 did not become ready in 2 seconds")
    }
    fn command(&mut self, c: u8, args: &[u8]) -> Result<Vec<u8>> {
        let mut tx = vec![1];
        tx.extend(frame(c, args));
        self.exchange(tx)?;
        ensure!(
            self.read_ready(6)? == ACK,
            "PN532 did not acknowledge command {c:02X}"
        );
        parse(c, &self.read_ready(96)?)
    }
    pub fn scan(&mut self) -> Result<Option<String>> {
        uid(&self.command(0x4a, &[1, 0])?)
    }
}

#[derive(Default)]
pub struct Gate {
    armed: bool,
    last: Option<String>,
    empty: u8,
}
impl Gate {
    pub fn update(&mut self, card: Option<String>) -> Option<String> {
        match card {
            None => {
                self.empty = self.empty.saturating_add(1);
                if self.empty >= 3 {
                    self.last = None;
                    self.armed = true
                }
                None
            }
            Some(tag) => {
                self.empty = 0;
                if !self.armed || self.last.as_ref() == Some(&tag) {
                    return None;
                }
                self.last = Some(tag.clone());
                Some(tag)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn get_firmware_request() {
        assert_eq!(frame(2, &[]), [0, 0, 255, 2, 254, 0xd4, 2, 0x2a, 0]);
    }
    #[test]
    fn response_and_checksum() {
        let mut reply = [0, 0, 255, 6, 250, 0xd5, 3, 0x32, 1, 6, 7, 0xe8, 0];
        assert_eq!(parse(2, &reply).unwrap(), [0x32, 1, 6, 7]);
        assert!(parse(3, &reply).is_err());
        reply[8] = 2;
        assert!(parse(2, &reply).is_err());
        assert!(parse(2, &reply[..8]).is_err());
    }
    #[test]
    fn tags() {
        assert_eq!(uid(&[0]).unwrap(), None);
        assert_eq!(
            uid(&[1, 1, 0, 4, 8, 4, 0, 0x11, 0x22, 0x33])
                .unwrap()
                .as_deref(),
            Some("00112233")
        );
        assert_eq!(
            uid(&[1, 1, 0, 4, 8, 7, 0, 1, 2, 3, 4, 5, 6])
                .unwrap()
                .as_deref(),
            Some("00010203040506")
        );
        assert!(uid(&[1, 1, 0, 4, 8, 7, 1]).is_err());
    }
    #[test]
    fn spi_is_lsb_first_in_both_directions() {
        let mut bytes = [0x01, 0x02, 0x03, 0xd4, 0x4a];
        reverse_wire_bits(&mut bytes);
        assert_eq!(bytes, [0x80, 0x40, 0xc0, 0x2b, 0x52]);
        reverse_wire_bits(&mut bytes);
        assert_eq!(bytes, [0x01, 0x02, 0x03, 0xd4, 0x4a]);
    }
    #[test]
    fn boot_with_card_requires_removal() {
        let mut gate = Gate::default();
        for _ in 0..20 {
            assert_eq!(gate.update(Some("A".into())), None);
        }
        for _ in 0..3 {
            assert_eq!(gate.update(None), None);
        }
        assert_eq!(gate.update(Some("A".into())), Some("A".into()));
        assert_eq!(gate.update(Some("A".into())), None);
    }
    #[test]
    fn malformed_frames_never_panic() {
        for len in 0..=260 {
            let frame = [
                0,
                0,
                255,
                len as u8,
                (len as u8).wrapping_neg(),
                0xd5,
                3,
                0,
                0,
            ];
            for end in 0..=frame.len() {
                assert!(parse(2, &frame[..end]).is_err());
            }
        }
        assert!(uid(&[]).is_err());
    }
    #[test]
    fn gate() {
        let mut g = Gate::default();
        let hits = ["A", "", "", "", "A", "A", "", "A", "B", "", "", "", "B"]
            .into_iter()
            .filter_map(|s| g.update((!s.is_empty()).then(|| s.to_owned())))
            .collect::<Vec<_>>();
        assert_eq!(hits, ["A", "B", "B"]);
    }
}
