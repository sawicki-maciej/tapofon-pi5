# Prepare a TrueNAS library

[Polski](library.pl.md) · [Install the player](../README.md) · [Maintenance](maintenance.md)

Start with one small SMB 3.1.1 share, for example `//nas.example/Tapofon`.
Use a separate account that can list directories, traverse them and read
the media. The share name must have no spaces. The player mounts it read-only
at `/srv/tapofon/nas`. In player commands replace the share root with `nas/`.
Do not create a second directory called nas inside the share.

## A working layout

```text
Tapofon/
├── Albumy/
│   └── Łąka/
│       ├── cover.jpg
│       ├── 01 - Świt.mp3
│       └── 02 - Wieczór.flac
├── Playlists/
│   └── Powrót.m3u8
└── Audiobooki/
    └── Podróż/
        ├── cover.jpg
        ├── 01 - Dom.flac
        └── 02 - Droga.flac
```

Only the two audiobook root names have special meaning. Use any other names
for albums or playlists. Spaces and Polish characters work in subdirectories.
Keep spelling and case consistent. Add the files to TrueNAS using a separate
writer account. Keep the player account read-only.

| Bind a card to | Behaviour |
| --- | --- |
| `nas/Albumy/Łąka` | All indexed tracks below this folder, including subfolders, sorted by path |
| `nas/Albumy/Łąka/02 - Wieczór.flac` | This track only |
| `nas/Playlists/Powrót.m3u8` | Listed tracks in file order, including duplicates |
| `nas/Audiobooki/Podróż` | The ordered chapters, starting at the saved position if available |

MP3 and FLAC are tested. Keep numeric prefixes the same width, such as
`01`, `02`, `10` or `001` through `120`. Use `CD 01` and `CD 02` for several
discs. The Track tag does not override file order. Binding a folder containing
a playlist selects the indexed audio below it. Bind the playlist itself for
custom order.

## Artwork and labels

1. Put a square JPEG named exactly `cover.jpg` beside each track that should
   use it. One file serves the whole folder. Repeat it in disc subfolders.
   A 600 × 600 or 1000 × 1000 image is a practical starting point. The Pi has
   ten seconds to read it.
2. If the file is absent or unreadable, the Pi tries the first embedded
   picture in MP3 (ID3 APIC) or FLAC. Embed a single front cover. Keep
   artwork local. The Pi centre-crops and scales it to 128 × 128 RGB565.
   Missing or invalid art leaves a note icon. It never prevents playback.
3. Set Title, Artist and Album in each track. A missing title falls back
   to the file name. The first Artist wins, then AlbumArtist. Unknown
   fields stay blank. Store text in Unicode NFC, including precomposed
   Polish letters. Long labels are limited to 70 characters and clipped
   to the display width. Other unsupported symbols become spaces.

With [panel v2](https://github.com/sawicki-maciej/tapofon-panel/blob/main/PROTOCOL.md),
the ring shows track progress. Times refer to the current file, and the
counter is its position in the queue. Turning the knob shows volume briefly.
Older panels retain basic controls and ASCII titles. If you replace art while
a track is playing, select music from another folder and return to reload it.

## Local playlists

Save the following as `Playlists/Powrót.m3u8` using UTF-8. Both .m3u and
.m3u8 work. The example plays the second track first, then the first twice.

```text
#EXTM3U
../Albumy/Łąka/02 - Wieczór.flac
../Albumy/Łąka/01 - Świt.mp3
../Albumy/Łąka/01 - Świt.mp3
```

Use one path per line, relative to the playlist file. Use forward slashes.
Blank lines and lines beginning with # are ignored. A UTF-8 BOM and CRLF
are accepted. Do not quote the paths. Parent references must stay inside
the share. URLs, drive letters, absolute paths, nested playlists, directories
and paths missing from MPD's index are rejected. The limits are 512 entries
and 256 KiB. Tapofon reads the playlist on each selection. The playlist
itself does not have to appear in `mpc listall`.

## Audiobooks

The player saves progress when **every** track in the selection is under
`Audiobooki/` or `Audiobooks/` at the share root. Bind a whole book to one
card. A playlist of those chapters also works. A mixed music/book queue
starts from the beginning. Removing a card keeps playback running.
Pause before putting a book away and allow two seconds for the checkpoint.

The separate `tapofon-bookmarks` service tracks the chapter and elapsed
seconds even without a panel. It saves locally about every ten seconds,
on chapter changes, pause, stop and queue changes. After a swipe it keeps the
old place until the new chapter has played for a minute or to its end. Until
then the card returns to the old place. For chapters under a minute MPD must
know the real length. An MP3 with a variable bitrate needs a header for that,
and `ffmpeg -i in.mp3 -c copy out.mp3` adds it. An abrupt shutdown
can lose recent seconds. A stop within the final two seconds of the last
chapter without an MPD error counts as completion. The next selection then
starts from the beginning. Restarting the device never initiates playback.

The key is the entire ordered list of track paths. Two cards with the
same list share progress. Reordering or renaming chapters gives a new
list. Use a new directory when replacing a book with a different recording.

## Index and test on the Pi

After `tapofon-setup`, verify the CIFS mount and files privately using
`tapofon-check`. This diagnostic returns zero even if a probe fails.
**Only update the index with a reachable, mounted share.**

```sh
mpc update --wait nas
mpc listall 'nas/Albumy/Łąka'
mpc volume 25
tapofon play 'nas/Playlists/Powrót.m3u8'
mpc -f '%file%' playlist
mpc status
```

Use the paths from your share. Replace the synthetic UIDs below with the
results of `tapofon scan`. Binding replaces any previous assignment for that UID.

```sh
tapofon bind 00112233 'nas/Albumy/Łąka'
tapofon bind 11223344 'nas/Playlists/Powrót.m3u8'
tapofon bind 22334455 'nas/Audiobooki/Podróż'
systemctl start tapofon
systemctl is-active tapofon-bookmarks
```

Reindex after adding, removing or retagging audio. For a test, pause in the
second chapter, wait two seconds, select music and return to the book.
Check chapter and time in `mpc status`. Keep file names, UIDs, network
details and the private bookmark files out of public issues.
