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

### Open

- Everything with a card: left on the reader, present at a cold start, a retry after a
  lost share, reading through the printed wall
- A start from the plug with this system
- Speaker off for half a minute while an album plays
- A whole album where the player will stand
- An idle night with the panel connected
- Cooling in the closed case
- The checks above again after two idle hours and on the next day
- Interruptions shorter than the 15 seconds between two checks of the speaker and the share
- Rollback of an update and recovery on a spare card
- The revision printed on the panel board

### Known faults

- The speaker can be connected without its audio link. The periodic check only connects it
  and does not repair that. Seen on the device on 2026-12-21, after a failed change of the
  sample rate and after a restart of BlueALSA.
- If the program is stopped while it loads an album, the tracks loaded so far stay in the
  queue of MPD and can start later without a card. Seen in a simulation.
