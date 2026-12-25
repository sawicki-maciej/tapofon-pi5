# Player bench record

Record date, Git commit, image checksum, board revisions and results of the checks in
section 7 of the [README](../README.md#7-check-before-assembly). Omit card IDs,
addresses, credentials and library paths. Keep the device apart from simulations.

## 2026-12-21 to 2026-12-24: first installation

- Board: Raspberry Pi 5 Model B Rev 1.0 with 4 GB, on the open bench, on 2.4 GHz Wi-Fi.
  No card reader and no case yet.
- Speaker: Edifier D12. Panel: CrowPanel 1.46" with the changes of tapofon-panel #2.
- A: the image of `fe930d4`, SHA-256
  `f2ae2099d9fd7020b19ab5ce2919c0be3a06b6260e2dfa364cac99cd031119b1`
- B: `e9c3835`, installed on the device with `nixos-rebuild` on 2026-12-22
- C: `7cfcb68`, the knob range of #3 on top of `e9c3835`, installed the same way on
  2026-12-23
- D: `7cfcb68` and `0ba3169`, #3 and the first version of #4, installed the same way on
  2026-12-23
- E: `9fd1ef5` of #4, which contains #3, installed the same way on 2026-12-24

### On the device

| Check | System | Result |
|---|---|---|
| Image on the card | A | read back and compared, equal |
| Update in place | B, C, D, E | no failed unit. The setup files and the password file stay |
| Restart by command | B, C | silent with an empty queue, no failed unit |
| Shutdown with `systemctl poweroff` | A | done once, before the speaker and the panel were in use |
| Speaker off for 130 seconds, player stopped | B | the audio link is back 12 seconds after the speaker, a new selection is heard |
| Share cut off for 38 seconds during music | A with the fixes of B | stops after 35 seconds and stays stopped, a new selection plays |
| Whole album | C | 12 tracks in 42 minutes, ends without repeating. In another room than planned |
| Data lines or power of the panel cut by software during music | C | the playing time goes on, the panel asks for the cover again |
| MPD restarted during music | C | stops with an empty queue, `play` starts nothing |
| 37 hours idle | B | no failed unit, the next selection plays. The panel was not connected |
| Temperature on the open bench | A, B, C | 35 to 56 °C, never throttled |
| Cover after the start of another album | D, E | after 0.9 to 3.6 seconds |
| Cover while the album plays on | D, E | at once with a `cover.jpg`, after 0.9 to 1.8 seconds with pictures attached to the tracks |
| Mount that fails at once, two test units | D | systemd's default limit switches the automount off after five failures. It stays on without the limit, as in E |

Selections were made with `tapofon play`, because there was no card reader.

### Simulated

- `scripts/check` with a null-output MPD, a virtual panel and a slow share
- Card gate, waiting taps, slow path checks and speaker loss: unit tests and
  `tests/scripts.sh`

## 2026-12-24: card reader and swipe

- Board: the same Pi with a PN532 V3 board on SPI, chip firmware 1.6. F on the open bench.
  Power and ground on pins 17 and 25, which carry the same signals as 1 and 6.
- F: `9fd1ef5` of #4 and `548888b` of #6, installed on the device with `nixos-rebuild`
- G: `9fd1ef5`, `b505506` of #6 and a first version of #7, installed the same way

### On the device

| Check | System | Result |
|---|---|---|
| Start with the reader | E | the program ends with `SAMConfiguration failed` |
| Start after a reset of the chip, which then sleeps as after power-up | program of F | 320 of 320 |
| Start after the plug was pulled | F, G | 2 of 2, the reader is ready 10.2 seconds after the kernel |
| The same with a card left on the reader | F | music 13 seconds after the reader was ready. The operator had been asked to lift the card and put it back, and reported no fault. It is not recorded whether the music waited for that |
| The same, card not recorded | G | nothing played in the 42 minutes after the start |
| One card still for 130 seconds | program of F | one selection, no read gap |
| Eleven cards one after another | program of F | each selected once |
| Five cards bound to albums | F | each started its album, and again after it was lifted. An unknown card changed nothing |
| Kernel log with the shorter read of #6 | G | no SPI warning |
| Swipes by hand in both directions | G | 17 of 18 changed the track once in the right direction. The panel missed one |
| Swipe during a pause | G | the track it leads to plays |
| Album started with a card | G | 10 tracks to the end, then silence |
| 100 minutes with cards, panel and music | G | no service started again, 49 °C |

The checks of the panel are in the bench record of tapofon-panel.

## 2026-12-25: the merged version

- Board: the same Pi with the same reader
- H: `633369a`, `main` with #4, #6 and #7 merged, installed the same way

### On the device

| Check | System | Result |
|---|---|---|
| Update in place | H | switched on for a trial first, then kept. No failed unit, the queue and the volume stay the same |
| Start after a stop without a shutdown, probably a power cut | G | the reader is ready 10.6 seconds after the kernel |
| Album started with a card | G | 12 tracks to the end, then silence |
| Two more cards bound, seven in all | H | each started its album, also while the other album was playing |

### Traffic of another computer during music

The Pi checks every 16 seconds whether the share answers for the playing file. All with G, and with the Pi on
2.4 GHz.

| Traffic of the other computer | Checks | Over 1 s | Longest |
|---|---|---|---|
| Download over 5 GHz, 317 MB at about 2.5 Mbit/s | 65 | 0 | 0.3 s |
| Download over the 2.4 GHz channel of the Pi, 282 MB at about 5 Mbit/s | 16 | 5 | 6.2 s |
| The end of this download, and a copy to the share at about 5 Mbit/s over the same channel | 7 | 5 | no answer in 10 s |
| The copy alone, held at 1.5 Mbit/s | 8 | 0 | 0.6 s |
| The copy alone, 4 Mbit/s on average. The copy program slowed it down when the router answered the Pi slowly | 30 | 11 | 3.8 s |

The music went on. The track that played during the missing answer took six seconds longer than it lasts,
and the player logged no lack of data. Two other tracks took their normal time although single checks took
six and nine seconds. So slow answers of the share alone do not tell whether the sound suffers.

## Open

- Two cards together on the reader, a retry after a lost share, reading through the printed
  wall, phones and bank cards
- The knob, a press and a swipe with H, and an audiobook with a card
- Speaker off for half a minute while an album plays
- A whole album where the player will stand
- An idle night with the panel connected
- Cooling in the closed case
- The checks above again after two idle hours and on the next day
- Interruptions shorter than the 15 seconds between two checks of the speaker and the share
- Rollback of an update and recovery on a spare card
- Shutdown with the power button of the Pi, and whether the button can be reached in the
  closed case
- The revision printed on the panel board
- Cold start with a card left on the reader for a minute. Nothing may play until it is lifted
  and put back
- Sound while the 2.4 GHz band is busy. It broke up for about five minutes on 2026-12-23 and
  for about ten minutes on G on 2026-12-25, while the answers of the share took seconds. Later
  that night they took seconds again. Whether the sound broke up then was not recorded. Wi-Fi and
  Bluetooth of the Pi share one radio. A network cable and Wi-Fi on 5 GHz are not tried

## Known faults

- The speaker can be connected without its audio link. The periodic check only connects it
  and does not repair that. Seen on the device on 2026-12-21, after a failed change of the
  sample rate and after a restart of BlueALSA.
- If the program is stopped while it loads an album, the tracks loaded so far stay in the
  queue of MPD and can start later without a card. Seen in a simulation.
- A phone, a bank card or another ISO 14443-4 card next to an ordinary card can start its
  album a second time when the ordinary card is taken away. While both lie there, the reader
  finds only the ordinary one, so the removal interval of the other runs out. Seen in a
  simulation of the chip.
- If the share does not answer or the speaker is switched off while an album is paused, the
  periodic check stops the album, and a press does not bring it back. Seen on the device on
  2026-12-23 for the share, read from the source for the speaker.
- An album that cannot be played gives no sign on the panel, because the protocol has no field
  for it. Read from the source.
- If MPD needs more than two seconds for an answer, for example while it opens a file on a slow
  share, the turn, press or swipe of that moment is dropped. Read from the source. On the device
  the panel got no status for 3.8 seconds twice on 2026-12-23, at a change of track and at a
  jump within a track. That fits one request that ran into the limit of two seconds.
- Two swipes and a press while MPD opens a file are carried out as a pause and a swipe. The
  music then plays on, and another press stops it. Seen in a simulation.
- In a folder without a `cover.jpg` the next track can wait up to ten seconds for its cover, if
  the picture of the track before is still being read. Found in a review, not seen on the
  device.
- After a restart of `tapofon-bookmarks` at a change of chapter the bookmark can follow up to a
  minute late. Found in a review, not seen on the device.
- While a panel is set up but unplugged, `tapofon-paneld` starts again about every four seconds
  and writes about 1.6 lines a second to the journal. The journal is limited to 64 MB, so older
  entries are lost. Seen on the device. To use the player without its panel, run
  `systemctl stop tapofon-paneld` and delete `/var/lib/tapofon-local/panel`. Stopping alone
  lasts only until the next restart. `tapofon-setup panel` with the link of the USB port sets the
  panel up again.

## Gaps in the tests

A review put one fault at a time into a copy of `23aa8a8`, the state before #6 and #7, and ran
the tests. They noticed two of fifteen. This has not been repeated since. Unnoticed were:

- a selection that no longer checks whether a newer one has replaced it
- a failed SPI read taken as an empty reader
- an unknown card that clears the queue, and a lifted card that stops the music
- bookmarks of another version that are used anyway
- `tapofon bind` that drops the other cards or replaces a damaged map
- `tapofon-paneld` ending when MPD does not answer
- no limit of 12 seconds for the share, no second check of the speaker and no stop after a
  timeout during a selection
- the password of the share printed by `tapofon-setup` or by the mount generator

Playing a track by its song id, which came with #7, has no test either. It needs a file that opens
slowly. The program itself does all of this right as far as the reviews could tell. These are the
places where a later change can break it unnoticed. The first point of
[issue 1](https://github.com/sawicki-maciej/tapofon-pi5/issues/1) asks for most of these tests.
