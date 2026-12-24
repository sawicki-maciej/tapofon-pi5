//! PN532 normal frames over SPI, ISO 14443A polling only. No tag writes.
//! See NXP UM0701-02 §§6–7 and Adafruit_CircuitPython_PN532/spi.py.
use anyhow::{bail, ensure, Context, Result};
use spidev::{SpiModeFlags, Spidev, SpidevOptions, SpidevTransfer};
use std::fs::File;
use std::thread::sleep;
use std::time::{Duration, Instant};

const ACK: &[u8] = &[0, 0, 255, 0, 255, 0];
const WAIT: Duration = Duration::from_secs(2);
/// After power-up the chip sleeps until select goes low. Its oscillator then
/// needs up to 2 ms. See UM0701-02 §6.3.2.3, §6.3.4.1 and figure 49.
const WAKE_US: u16 = 5_000;
/// A waking chip can lose the first command. The driver then sends it again, as
/// UM0701-02 §6.2.3 asks for the serial link after 15 ms without an ACK. For SPI
/// the manual gives no rule.
const ACK_WAIT: Duration = Duration::from_millis(50);
const TRIES: u32 = 5;
/// Enough for one card with an activation answer (ATS) of up to 35 bytes. The Pi
/// moves transfers over 64 bytes by DMA, where some kernels log a false warning,
/// about 120 lines a minute.
const REPLY: usize = 60;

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

/// One select phase: select goes low, `lead` microseconds pass, the bytes move.
trait Bus {
    fn phase(&mut self, lead: u16, tx: &[u8], rx: &mut [u8]) -> std::io::Result<()>;
}

impl Bus for Spidev {
    fn phase(&mut self, lead: u16, tx: &[u8], rx: &mut [u8]) -> std::io::Result<()> {
        let mut data = SpidevTransfer::read_write(tx, rx);
        if lead == 0 {
            return self.transfer(&mut data);
        }
        // One message, so select stays low between the pause and the bytes.
        self.transfer_multiple(&mut [SpidevTransfer::delay(lead), data])
    }
}

struct Chip<B> {
    bus: B,
}

impl<B: Bus> Chip<B> {
    fn start(bus: B) -> Result<Self> {
        let mut chip = Self { bus };
        chip.command(0x14, &[1, 0x14, 0])
            .context("SAMConfiguration failed. Check SPI, CS on GPIO5 and 3.3 V power")?;
        let version = chip.command(2, &[])?;
        ensure!(
            version.len() == 4 && version[0] == 0x32,
            "Unknown chip: {version:02X?}"
        );
        eprintln!("PN532 firmware {}.{}", version[1], version[2]);
        // Two activation attempts per request, then an empty field yields NbTg=0.
        // An ordinary card selected by the last request ignores the first one.
        chip.command(0x32, &[0x05, 0xff, 0x01, 0x01])?;
        Ok(chip)
    }
    fn exchange(&mut self, lead: u16, mut tx: Vec<u8>) -> Result<Vec<u8>> {
        // PN532 speaks LSB first. Keep the kernel in native MSB mode.
        reverse_wire_bits(&mut tx);
        let mut rx = vec![0u8; tx.len()];
        self.bus.phase(lead, &tx, &mut rx)?;
        reverse_wire_bits(&mut rx);
        Ok(rx.into_iter().skip(1).collect())
    }
    fn read_ready(&mut self, wait: Duration, len: usize) -> Result<Option<Vec<u8>>> {
        let start = Instant::now();
        loop {
            sleep(Duration::from_millis(5));
            if self.exchange(0, vec![2, 0])?.first() == Some(&1) {
                let mut tx = vec![0; len + 1];
                tx[0] = 3;
                return self.exchange(0, tx).map(Some);
            }
            if start.elapsed() >= wait {
                return Ok(None);
            }
        }
    }
    fn command(&mut self, c: u8, args: &[u8]) -> Result<Vec<u8>> {
        let mut tx = vec![1];
        tx.extend(frame(c, args));
        for _ in 0..TRIES {
            // Select has to stay low from the pause to the end of the command.
            self.exchange(WAKE_US, tx.clone())?;
            if self.read_ready(ACK_WAIT, 6)?.as_deref() == Some(ACK) {
                let reply = self.read_ready(WAIT, REPLY)?;
                return parse(c, &reply.context("PN532 did not answer in 2 seconds")?);
            }
        }
        bail!("PN532 did not acknowledge command {c:02X}")
    }
    fn scan(&mut self) -> Result<Option<String>> {
        uid(&self.command(0x4a, &[1, 0])?)
    }
}

pub struct Reader {
    chip: Chip<Spidev>,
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
        Ok(Self {
            chip: Chip::start(bus)?,
            _lock: lock,
        })
    }
    pub fn scan(&mut self) -> Result<Option<String>> {
        self.chip.scan()
    }
}

const MIN_EMPTY_READS: u32 = 3;

pub fn removal_delay(value: &str) -> Result<Duration> {
    let ms = value
        .trim()
        .parse::<u64>()
        .context("Invalid removal delay")?;
    ensure!((500..=10_000).contains(&ms), "Use 500 to 10000 ms");
    Ok(Duration::from_millis(ms))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Ready,
    Selected(String),
    Gap { reads: u32, elapsed: Duration },
}

struct Absence {
    since: Instant,
    reads: u32,
}

/// A card on the reader. `tag` is None for whatever lay there at the start.
struct Resting {
    tag: Option<String>,
    absence: Option<Absence>,
}

pub struct Gate {
    delay: Duration,
    resting: Vec<Resting>,
}

impl Gate {
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            resting: vec![Resting {
                tag: None,
                absence: None,
            }],
        }
    }

    // Only successful polls count. A timer or a slow SPI transaction alone cannot
    // remove a card. Startup uses the same confirmation window. The chip reports
    // two ordinary cards in turn, so each has its own window and starts only once.
    pub fn update(&mut self, card: Option<String>, now: Instant) -> Option<Event> {
        let (delay, before) = (self.delay, self.resting.len());
        let mut known = false;
        let mut gap = None;
        self.resting.retain_mut(|resting| {
            if card.is_some() && (resting.tag.is_none() || resting.tag == card) {
                known = true;
                gap = resting.absence.take().filter(|_| resting.tag.is_some());
                return true;
            }
            let absence = resting.absence.get_or_insert(Absence {
                since: now,
                reads: 0,
            });
            absence.reads = absence.reads.saturating_add(1);
            absence.reads < MIN_EMPTY_READS || now.duration_since(absence.since) < delay
        });
        match card {
            None if before > 0 && self.resting.is_empty() => Some(Event::Ready),
            Some(tag) if !known => {
                self.resting.push(Resting {
                    tag: Some(tag.clone()),
                    absence: None,
                });
                Some(Event::Selected(tag))
            }
            Some(_) if self.resting.len() == 1 => gap.map(|gap| Event::Gap {
                reads: gap.reads,
                elapsed: now.duration_since(gap.since),
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PN532 just after power-up. It speaks LSB first.
    #[derive(Default)]
    struct FakeChip {
        awake: bool,
        lost: u32,
        nack: bool,
        other_chip: bool,
        attempts: u8,
        card: bool,
        selected: bool,
        replies: Vec<Vec<u8>>,
    }

    impl FakeChip {
        fn answer(&mut self, command: &[u8]) -> Vec<u8> {
            match command {
                [0x14, 1, 0x14, 0] => vec![],
                [2] => vec![0x32 + u8::from(self.other_chip), 1, 6, 7],
                [0x32, 5, _, _, retries] => {
                    self.attempts = retries + 1;
                    vec![]
                }
                [0x4a, 1, 0] => {
                    // A selected card ignores the first attempt.
                    self.selected = self.card && self.attempts > u8::from(self.selected);
                    if self.selected {
                        vec![1, 1, 0, 4, 8, 4, 0, 0x11, 0x22, 0x33]
                    } else {
                        vec![0]
                    }
                }
                _ => panic!("Unexpected command {command:02X?}"),
            }
        }
    }

    impl Bus for FakeChip {
        fn phase(&mut self, lead: u16, tx: &[u8], rx: &mut [u8]) -> std::io::Result<()> {
            assert!(tx.len() <= 64, "This transfer would use DMA");
            let mut tx = tx.to_vec();
            reverse_wire_bits(&mut tx);
            // Each phase ends with select high. An early release or an early
            // first bit leaves a sleeping chip asleep.
            self.awake |= lead >= 2_000 && tx[0] == 1 && tx[7] == 0x14;
            match tx[0] {
                _ if !self.awake => {}
                1 if self.lost > 0 => {
                    self.lost -= 1;
                    self.awake = false;
                }
                1 => {
                    let data = self.answer(&tx[7..tx.len() - 2]);
                    // A reply is a frame with 0xd5 in place of 0xd4.
                    let mut reply = frame(tx[7] + 1, &data);
                    reply[5] += 1;
                    reply[7 + data.len()] = reply[7 + data.len()].wrapping_sub(1);
                    let nack: &[u8] = &[0, 0, 255, 255, 0, 0];
                    let ack = if self.nack { nack } else { ACK };
                    self.replies = vec![reply, ack.to_vec()];
                }
                2 => rx[1] = u8::from(!self.replies.is_empty()),
                _ => {
                    let reply = self.replies.pop().unwrap();
                    rx[1..=reply.len()].copy_from_slice(&reply);
                }
            }
            reverse_wire_bits(rx);
            Ok(())
        }
    }

    #[test]
    fn a_chip_that_sleeps_after_power_up_is_woken() {
        let mut chip = Chip::start(FakeChip::default()).unwrap();
        assert_eq!(chip.scan().unwrap(), None);
    }

    #[test]
    fn a_command_without_an_ack_is_sent_again() {
        for (lost, starts) in [(TRIES - 1, true), (TRIES, false)] {
            let bus = FakeChip {
                lost,
                ..FakeChip::default()
            };
            assert_eq!(Chip::start(bus).is_ok(), starts);
        }
    }

    #[test]
    fn another_chip_or_a_refused_command_stops_the_start() {
        for nack in [true, false] {
            let bus = FakeChip {
                nack,
                other_chip: !nack,
                ..FakeChip::default()
            };
            assert!(Chip::start(bus).is_err());
        }
    }

    #[test]
    fn a_resting_card_answers_every_request() {
        let mut chip = Chip::start(FakeChip::default()).unwrap();
        for card in [true, true, true, false, true] {
            chip.bus.card = card;
            assert_eq!(chip.scan().unwrap().as_deref(), card.then_some("00112233"));
        }
    }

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
        // The chip refuses a command with this error frame.
        assert!(parse(2, &[0, 0, 255, 1, 255, 0x7f, 0x81, 0, 0]).is_err());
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
    fn poll(gate: &mut Gate, start: Instant, ms: u64, card: &str) -> Option<Event> {
        gate.update(
            (!card.is_empty()).then(|| card.into()),
            start + Duration::from_millis(ms),
        )
    }

    fn ready(start: Instant, ms: u64) -> Gate {
        let mut gate = Gate::new(Duration::from_millis(ms));
        for time in [0, 100, ms - 1] {
            assert_eq!(poll(&mut gate, start, time, ""), None);
        }
        assert_eq!(poll(&mut gate, start, ms, ""), Some(Event::Ready));
        assert_eq!(poll(&mut gate, start, ms + 100, ""), None);
        gate
    }

    #[test]
    fn boot_with_card_requires_confirmed_removal() {
        let start = Instant::now();
        let mut g = Gate::new(Duration::from_millis(1500));
        for (t, id) in [
            (0, "A"),
            (300, ""),
            (500, ""),
            (700, ""),
            (800, "A"),
            (5000, "A"),
            (6000, ""),
            (8000, ""),
        ] {
            assert_eq!(poll(&mut g, start, t, id), None);
        }
        // Two empty reads far apart are insufficient.
        assert_eq!(poll(&mut g, start, 8100, ""), Some(Event::Ready));
        assert_eq!(
            poll(&mut g, start, 8200, "A"),
            Some(Event::Selected("A".into()))
        );
    }

    #[test]
    fn intermittent_reads_do_not_restart_a_held_card() {
        let start = Instant::now();
        let mut g = ready(start, 1500);
        assert_eq!(
            poll(&mut g, start, 1700, "A"),
            Some(Event::Selected("A".into()))
        );
        for cycle in 0..100 {
            let at = 1800 + 1600 * cycle;
            for i in 0..15 {
                assert_eq!(poll(&mut g, start, at + i * 100, ""), None);
            }
            assert_eq!(
                poll(&mut g, start, at + 1499, "A"),
                Some(Event::Gap {
                    reads: 15,
                    elapsed: Duration::from_millis(1499)
                })
            );
            assert_eq!(poll(&mut g, start, at + 1500, "A"), None);
        }
    }

    #[test]
    fn new_card_is_immediate_and_repeating_requires_a_full_gap() {
        let start = Instant::now();
        let mut g = ready(start, 2500);
        for (t, id) in [(2700, "A"), (2800, "B")] {
            assert_eq!(poll(&mut g, start, t, id), Some(Event::Selected(id.into())));
        }
        for t in [3000, 3500, 4500, 5499] {
            assert_eq!(poll(&mut g, start, t, ""), None);
        }
        assert_eq!(poll(&mut g, start, 5500, ""), Some(Event::Ready));
        assert_eq!(
            poll(&mut g, start, 5600, "B"),
            Some(Event::Selected("B".into()))
        );
        assert_eq!(poll(&mut g, start, 5700, "B"), None);
    }

    #[test]
    fn two_cards_on_the_reader_start_once_each() {
        let start = Instant::now();
        let mut g = ready(start, 1500);
        let mut polls = |from: u64, cards: [&str; 2]| -> Vec<(u64, Event)> {
            (0..40)
                .map(|i| (from + i * 100, cards[i as usize % 2]))
                .filter_map(|(t, id)| Some((t, poll(&mut g, start, t, id)?)))
                .collect()
        };
        let selected = |id: &str| Event::Selected(id.into());
        assert_eq!(polls(2000, ["A", "A"]), [(2000, selected("A"))]);
        assert_eq!(polls(6000, ["B", "A"]), [(6000, selected("B"))]);
        // The first card leaves and comes back while the second one stays.
        assert_eq!(polls(10_000, ["B", "B"]), []);
        assert_eq!(polls(14_000, ["A", "B"]), [(14_000, selected("A"))]);
        assert_eq!(polls(18_000, ["", ""]), [(19_500, Event::Ready)]);
    }

    #[test]
    fn a_card_keeps_its_window_while_another_one_is_read() {
        let start = Instant::now();
        let mut g = ready(start, 1500);
        for (t, id) in [(2000, "A"), (2100, "B")] {
            assert_eq!(poll(&mut g, start, t, id), Some(Event::Selected(id.into())));
        }
        for t in (2200..3600).step_by(100) {
            assert_eq!(poll(&mut g, start, t, "B"), None);
        }
        assert_eq!(poll(&mut g, start, 3599, "A"), None);
        for t in (3700..=5200).step_by(100) {
            assert_eq!(poll(&mut g, start, t, "B"), None);
        }
        assert_eq!(
            poll(&mut g, start, 5300, "A"),
            Some(Event::Selected("A".into()))
        );
    }

    #[test]
    fn delay_range_matches_the_nix_option() {
        for ms in ["500", "1500\n", "10000"] {
            assert!(removal_delay(ms).is_ok());
        }
        for ms in ["", "0", "499", "10001", "oops", "1.5"] {
            assert!(removal_delay(ms).is_err());
        }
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
}
