# Changelog

All notable changes. The version number lives in `VERSION`; the release workflow takes the notes of
a release from the section with its number.

## [1.0.0] - not released yet

The first release. Everything below was added since the first prototype (v0.1.0).

### Sync and quality
- Copies albums into `/Music/<Album>/` for RepriseOS Folder Sync, with FAT32-safe names, a preview
  before anything is written, and a SHA-256 check of every copy.
- Reads FLAC, Opus, Vorbis, WavPack and hi-res WAV/AIFF, and checks per file what the iPod can play.
- Converts songs the iPod cannot play (above 96 kHz, more than two channels) on the iPod copy, in pure
  Rust, with an optional **Save battery** mode; single songs can be added on their own.
- Takes the track order from the file name when TRACKNUMBER is missing and the names are clear.
- Progress, time left, **Cancel** and a Sync Log for syncs, conversions and writes; FLAC tags are
  written in place on the iPod copy.

### A. Name the song, not the album
- Progress dialogs, confirmations, summaries, the Sync Log and the Undo list name the song when one
  song is touched, the album for several songs of one album, and "N albums" for several albums.

### B. RepriseOS extensions
- The Device screen shows every extension (Folder Sync, Codec, FLAC, Opus, Vorbis, WavPack, Hi-Res
  WAV/AIFF) as Installed or Missing, with what it is needed for and a warning when songs need a
  missing one.
- `PODSYNC_SIMULATE_MISSING_EXTENSIONS` pretends extensions are missing; `scripts/make-fake-ipod.sh`
  builds a throw-away fake iPod.

### C. Quality choices
- The Fix dialog offers **Make it playable**, **Save battery**, **Leave it as it is** and **Remove
  from iPod** for unplayable songs.
- **Lower quality to save battery…** rebuilds songs from the ORIGINALS in the music folder, with a
  preview, checksums, progress and Cancel.

### D. Mount and eject on Linux
- Mount and eject the iPod through udisks2 on D-Bus (no sudo, no force, never fsck or format), with
  "iPod found but not mounted", **Mount** and an automatic-mount setting.

### E. Covers
- A strict cover check (exactly 320×320, baseline JPEG, 4:2:0, 8-bit, no restart markers, no extra
  metadata) and **Fix covers** that rebuild the cover from the original picture (profile A, or B with
  optimized tables), with a preview, checksum, and Undo. `docs/covers.md` says what is proven.

### F. Folder Sync log
- Reads `Reprise/FolderSync.log` (read-only) and shows "Last Folder Sync run" with the covers the
  iPod rejected.

### G. Cover Check
- A Cover Check screen with a status per album (OK, Needs fix, Rejected by iPod, Marked as wrong, No
  cover file, Unreadable), filters, **Fix all that need fixing**, **Copy report**, and "waiting for the
  iPod" until you check the log again.

### Fix all
- **Fix all** on the Issues tab: one preview, one batch choice for unplayable songs, one
  confirmation, one album at a time, **Cancel**, and **Undo all**.
- The Fix and Fix all dialogs have a fixed header and footer, show the folder of each album, group
  equal "Needs your input" problems, and the Fix dialog offers **Edit tags…** for tag problems.

### Fixes in this release
- The extension rows and health check counted the iPod and the music folder as one number; they are
  now counted apart ("on this iPod", "in your music folder"), and a missing extension is only a real
  warning when songs on this iPod need it.
- Screens refresh after a write and scans are no longer duplicated; the cover.jpg from the music folder
  is offered when the iPod copy has none.

### Project
- One source for the version (`VERSION`, `scripts/version.py`); a release workflow with a dry run;
  README, About window, `CONTRIBUTING.md`.
- Links in the app (repriseos.com, the RepriseOS Installer, PodSync on GitHub) now open in your
  default browser; if that fails, the address is shown with a Copy button.
- The Eject button is now at the top of the Device screen, in the iPod card, so you no longer have to
  scroll down to eject.
