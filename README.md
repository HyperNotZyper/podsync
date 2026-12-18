> [!WARNING]
> **Written by AI.** PodSync's code is written by AI (Anthropic's Claude, through Claude Code). The maintainer tests it on a real iPod and reviews the changes before they are merged, but it has not been independently audited, and it has only been tested on one iPod Classic (120 GB, MB562) with RepriseOS, on Linux. It is built to never write the iPod's music database and to ask before it changes or deletes anything, but bugs are possible. Use it at your own risk and keep a backup of your music and your iPod. PodSync is unofficial and not affiliated with or endorsed by Apple, RepriseOS or Anthropic.

<p align="center"><img src="assets/logo.png" alt="PodSync logo" width="128" height="128"></p>

# PodSync

<!-- version -->**v1.0.0**<!-- /version -->

PodSync puts music on an iPod Classic that runs RepriseOS with the **Codec** and **Folder Sync**
extensions, plus the format extensions your music needs (see below). It copies albums from your
music folders into `/Music/<Album>/` on the iPod, writes a cover the iPod can show, fixes tags that
would split an album, and ejects the iPod safely so Folder Sync can import the music.

PodSync never touches `iPod_Control/iTunes` and never builds an iTunesDB: Folder Sync does that
from `/Music` when you eject, or when you choose Settings › Folder Sync on the iPod.

## Features

**Copying music**
- Copies albums into `/Music/<Album>/` on the iPod for RepriseOS Folder Sync, with FAT32-safe
  names, after a preview of every copy, cover and tag change. Each copy is checked against the
  original (size and SHA-256). One song or a few songs of an album can be added on their own.
- Reads FLAC, Opus, Vorbis, WavPack and hi-res WAV/AIFF (plus MP3 and M4A/M4B/MP4 files, which the
  iPod plays natively), and checks per file what the iPod can play.
- Writes `cover.jpg` (320×320, baseline, 4:2:0) from the picture in the music folder or from the art
  inside the files.
- Takes the track order from file names when the TRACKNUMBER tag is missing and the names are clear.

**Songs the iPod cannot play, or plays at a battery cost**
- Hi-res files above what the iPod handles can be converted on the iPod copy: **Make it playable**
  or **Save battery** (16-bit FLAC at 44.1 or 48 kHz). **Lower quality to save battery…** rebuilds
  songs from the ORIGINALS in your music folder. No ffmpeg or sox is needed.

**Fixing what is on the iPod**
- **Library** with the tabs Albums, Songs and Issues (and an artist list), quality on every album and
  song, and a Fix dialog per album: track numbers, merging albums that the iPod would
  show twice, mixed covers, missing covers, unplayable songs. Tag changes are backed up and have
  Undo; **Edit tags…** opens the tag editor.
- **Fix all** (Issues tab) fixes every album that can be fixed without your decision, with one
  preview and one confirmation; **Undo all** puts the batch back where an Undo exists.
- **Cover Check** and **Fix covers**: checks every cover against the known requirements, reads
  `Reprise/FolderSync.log` (read-only) for covers the iPod rejected, and rewrites covers from the
  original picture with Undo.

**Device**
- Every RepriseOS extension on its own row (installed or missing, with how many songs on this iPod
  and in your music folder need it), health checks, and `PODSYNC_SIMULATE_MISSING_EXTENSIONS` to
  try a missing extension without touching the iPod.
- Mount and eject through udisks2 on Linux (no sudo, never fsck or format).

**While it works**
- Progress, time left, **Cancel**, and a Sync Log of everything PodSync did.

**What PodSync does NOT do**
- It never writes the iTunesDB or the artwork database, and never writes in `iPod_Control/iTunes`.
- It never installs RepriseOS extensions: use the
  [RepriseOS Installer](https://github.com/RepriseOS/installer).
- It never changes the original files in your music folder.
- It never overwrites or deletes without asking first.

## Platforms

Only **Linux (Arch / CachyOS with KDE)** has been tried on real hardware. **Windows** builds in CI
(NSIS and MSI installers) but has not been run on a real machine. There is no macOS build.

## Made for RepriseOS

PodSync is an unofficial tool, not affiliated with RepriseOS. It is made to work with RepriseOS, and the UI style and parts of the code come from the RepriseOS Installer (GPL-3.0). It works with RepriseOS and its Folder Sync extension only: PodSync prepares files, folders and covers, and never writes the iTunesDB, so music will not show up on stock Apple firmware.

- [RepriseOS Installer](https://github.com/RepriseOS/installer): installs RepriseOS and its extensions (PodSync installs nothing itself).
- [RepriseOS extensions](https://github.com/RepriseOS/extensions): Folder Sync, Codec, FLAC, Opus and the others.

## Install

Download the file for your system from the [Releases page](https://github.com/HyperNotZyper/podsync/releases).

| System | File | Install |
| --- | --- | --- |
| Windows | `.exe` (installer) or `.msi` | Double-click it. |
| Debian / Ubuntu | `podsync_*.deb` | `sudo apt install ./podsync_*.deb` |
| Fedora | `podsync-*.rpm` | `sudo dnf install ./podsync-*.rpm` |
| Arch | `podsync-*.pkg.tar.zst` | `sudo pacman -U podsync-*.pkg.tar.zst` |
| Any Linux | `.AppImage` | `chmod +x PodSync*.AppImage && ./PodSync*.AppImage` |

**Windows.** Run the `.exe` (installs for your user only) or the `.msi`. Not tried on a real machine.

**Debian / Ubuntu.** `sudo apt install ./podsync_*.deb` (pulls in the web view and GTK, recommends
`udisks2`).

**Fedora.** `sudo dnf install ./podsync-*.rpm`.

**Arch.** `sudo pacman -U podsync-*.pkg.tar.zst` (`udisks2` is optional). This is the one
tried on real hardware.

**Any Linux.** The `.AppImage`: `chmod +x PodSync*.AppImage && ./PodSync*.AppImage`.

The packages install the program, the menu entry (`podsync.desktop`) and the icon, so KDE and GNOME
show PodSync with its own icon. Remove it with `sudo apt remove podsync`, `sudo dnf remove podsync`
or `sudo pacman -R podsync`. On Linux, `udisks2` is used to mount and eject the iPod.

### Build it yourself

On Arch, from a checkout:

```sh
cd packaging/arch && makepkg -si
```

This builds PodSync from the source with pnpm and cargo and installs it as the package `podsync`
(remove it with `sudo pacman -R podsync`). The same `PKGBUILD` works for the AUR: outside a
checkout it downloads the tagged source from https://github.com/HyperNotZyper/podsync; run
`updpkgsums` first (the tag must exist).

Without a package, for your user only (`~/.local/bin/podsync`, menu entry and icon; no root):

```sh
sudo pacman -S --needed pnpm rust webkit2gtk-4.1 base-devel && ./scripts/install.sh && podsync
```

Run `./scripts/install.sh` again to update, or `./scripts/install.sh --uninstall` to remove it.

Packages for every system, from a checkout (needs `pnpm`, `cargo` and the Tauri build tools):

```sh
pnpm install
NO_STRIP=true pnpm tauri build --bundles deb,rpm,appimage   # Linux
pnpm tauri build --bundles nsis,msi                         # Windows
```

They are written to `target/release/bundle/`. `NO_STRIP=true` is needed on Arch, because the
bundler's `strip` does not understand Arch's newer binaries. Releases are built automatically in
GitHub Actions (see "Releases and versions" below); a run can also be started by hand from
Actions → Release.

## Requirements

PodSync needs nothing extra to downsample hi-res music: the converter is built in (pure Rust), so no
ffmpeg, flac or sox is needed.

**To run**

| | Linux | Windows |
| --- | --- | --- |
| Web view | `webkit2gtk-4.1` | WebView2 (already part of Windows 10/11; the installer fetches it if missing) |
| Mount and eject the iPod (optional) | `udisks2` | nothing |
| Arch | `sudo pacman -S webkit2gtk-4.1 gtk3 udisks2` | |
| Debian / Ubuntu | `sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0 udisks2` | |
| Fedora | `sudo dnf install webkit2gtk4.1 gtk3 udisks2` | |
| Windows | | `winget install Microsoft.EdgeWebView2Runtime` |

The `.deb` and `.rpm` packages pull in the web view and GTK themselves and recommend `udisks2`; the Arch package lists `udisks2` as an optional dependency. Without it PodSync still works with an iPod your system mounted, and the Device screen says that Mount and Eject need udisks2.

**To build from source**

| | Linux | Windows |
| --- | --- | --- |
| Toolchain | Rust (stable), Node.js 22+, pnpm | Rust (stable), Node.js 22+, pnpm |
| Tauri libraries | webkit2gtk-4.1, GTK 3, librsvg, libayatana-appindicator, patchelf, a C compiler | Visual Studio Build Tools (C++ workload), WebView2 |
| Installers | `rpm` and `libfuse2` for the AppImage | NSIS and WiX (Tauri downloads them) |
| Arch | `sudo pacman -S --needed base-devel rust nodejs pnpm webkit2gtk-4.1 gtk3 librsvg libayatana-appindicator patchelf udisks2` | |
| Debian / Ubuntu | `sudo apt install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev libssl-dev librsvg2-dev libayatana-appindicator3-dev libudev-dev patchelf rpm libfuse2 nodejs npm && npm i -g pnpm` | |
| Fedora | `sudo dnf install @development-tools webkit2gtk4.1-devel gtk3-devel openssl-devel librsvg2-devel libayatana-appindicator-gtk3-devel patchelf rpm-build nodejs && npm i -g pnpm` | |
| Windows | | `winget install Rustlang.Rustup OpenJS.NodeJS pnpm.pnpm Microsoft.VisualStudio.2022.BuildTools Microsoft.EdgeWebView2Runtime` |

## First run

Your iPod needs RepriseOS with the **Folder Sync** and **Codec** extensions, plus the extension for
each format you put on it (FLAC, Opus, Vorbis, WavPack, Hi-Res WAV/AIFF). PodSync installs none of
them: use the [RepriseOS Installer](https://github.com/RepriseOS/installer). The Device screen's
"RepriseOS extensions" check says which ones your music needs and which are missing. Then connect
the iPod, open PodSync, pick your music folder and choose what to sync; you always see a preview
before anything is copied.

## Project status

PodSync 1.0 is the first release. It works on the maintainer's iPod Classic (120 GB, MB562) with
RepriseOS on Linux. Treat it as young software: back up your music and your iPod first.

## Known limitations

- Tested on one iPod and one operating system (see Platforms).
- PodSync cannot see what the iPod screen shows. *OK* in Cover Check means the file meets the known
  requirements and the Folder Sync log did not reject it; check a few covers on the iPod itself.
  What the iPod really accepts is not fully known (see [docs/covers.md](docs/covers.md)).
- The Folder Sync log has no timestamps, so PodSync only says "from the last Folder Sync run".
- Conversions have no Undo (the original stays in your music folder).
- The `.rvx` extension file names are the ones PodSync has used from the start; the RepriseOS
  repository confirms the extension ids but not the file names.
- Mount and eject on real hardware (matching the iPod by USB vendor "Apple" and model "iPod…") is
  only confirmed on the maintainer's iPod.

## FAQ

**Does PodSync work with stock Apple firmware or iTunes?** No. It prepares files for RepriseOS
Folder Sync and never writes an iTunesDB.

**Does it install the extensions?** No. Use the RepriseOS Installer.

**Will it change my music folder?** No. Only copies on the iPod change, and the originals are what
conversions are rebuilt from.

**Something went wrong with a fix. Can I go back?** Tag and cover fixes have Undo (and Fix all has
Undo all). Conversions do not; sync the album again from your music folder.

**A song shows 0:00.** The extension for its format is missing on the iPod. The Device screen says
which one.

## How PodSync is made

PodSync's code is written by AI (Claude, through Claude Code). The maintainer directs the design
and decides what is built, tests it on a real iPod, reads the changes and decides what is pushed.
The tests run in CI on Linux and Windows. There is no separate review or audit procedure beyond
that.

## Dependencies

Dependency updates come in automatically through Dependabot, every Monday. Minor and patch updates
are merged by themselves once the tests pass on Linux and Windows; major updates are looked at by
hand. A weekly audit checks the Rust and npm dependencies for known vulnerabilities.

## Releases and versions

The version lives in one file, `VERSION` (`X.Y.Z`). `python3 scripts/version.py` shows it
(`print`), checks that every file agrees (`check`, also run by CI) and changes it everywhere
(`set X.Y.Z`, `bump patch|minor|major`): `package.json`, both `Cargo.toml` files, `Cargo.lock`,
`tauri.conf.json` (the deb, rpm, AppImage and Windows installers take their name from it), the
PKGBUILD and the version line under the title of this README. The app shows the version from its
own metadata.

The `release.yml` workflow builds the version in `VERSION`: for a push to `main` that changes
`VERSION`, or by hand (Actions → Release → *Run workflow*, with *bump* `none`, `patch`, `minor` or
`major` and *dry run*, on by default). It stops with a message when `scripts/version.py check`
fails, the tag `vX.Y.Z` exists, the version is not higher than the newest tag, or `CHANGELOG.md` has
no `## [X.Y.Z]` section. A real release (tag, GitHub Release with the files, `SHA256SUMS` and the
CHANGELOG section as notes) only happens when the repository variable `RELEASES_ENABLED` is `true`
(Settings → Secrets and variables → Actions → Variables) **and** *dry run* is off. Otherwise the
files are only built and kept as workflow artifacts.

## Using it

- **Sync Music**: browse your music folder, press **Add** on albums and then **Sync**. You first
  see a preview of every copy, cover and tag change; nothing is written before you confirm.
  Each copy is checked against the original (size and SHA-256). **Cancel** stops the sync and
  removes the file being written.
- **Library**: what is on the iPod. Edit tags, merge a split album into one, choose another
  cover or remove an album. Every tag change is backed up first and can be undone.
- **Fix all** (Library, Issues tab): one combined preview for every album with a warning, one
  choice for songs the iPod cannot play (*Make it playable* or *Save battery*; never *Remove*) and
  one confirmation. Albums that need your input are listed apart. Albums are fixed one at a time;
  one that fails does not stop the rest, Cancel stops after the album in hand, and **Undo all**
  puts back every album that had an Undo (conversions have none: the original stays in your music
  folder).
- **Device**: storage and health checks with a fix for each problem, and **Eject safely**.
  The extension rows say how many songs need each extension *on this iPod* and *in your music folder*, never one mixed number. **Last Folder Sync run** reads `Reprise/FolderSync.log` (read-only) and lists the covers the iPod
  rejected, each with a **Fix cover** button.
- **Cover Check** (from the Device screen): reads every album's cover without changing anything.
  Each album is *OK*, *Needs fix*, *Rejected by iPod* (named in the Folder Sync log), *Marked as
  wrong* (you pressed **Looks wrong on the iPod**; kept only on this computer), *No cover file* or
  *Unreadable*. **Fix** makes a new 320×320 cover from the original picture (profile A, or profile
  B with optimized tables when A was already tried), after a preview; the old cover goes to Undo.
  A fixed cover stays *waiting for the iPod* until you run Folder Sync on the iPod and press
  **I ran the import, check the log**. PodSync cannot see what the iPod screen shows, so *OK* is
  never "verified on the iPod". **Copy report** gives plain text with iPod-relative paths only.

- **Quality** is shown on every album and song: `FLAC · 16-bit · 44.1 kHz`, `MP3 · 320 kbps`.
  Albums with different qualities show a range or "Mixed quality".
- **Songs the iPod cannot play** (FLAC above 96 kHz or with more than two channels) are listed
  before the sync. You choose **Convert (downsample)**, **Skip these songs** or **Cancel**, and can
  remember the choice (changeable on the Device screen). Only the copy on the iPod is converted, in
  pure Rust, with tags and cover kept; each result is decoded again and checked before it counts.
  Only FLAC, WAV and AIFF can be converted; other formats are skipped. The optional **Save battery**
  setting also converts songs above 16-bit / 48 kHz. Songs already on the iPod that cannot play get
  a **Convert** or **Remove from iPod** fix on the Device screen, always after confirmation.
  In the Fix dialog an unplayable song offers **Make it playable** (the default: only as far down as
  the iPod needs), **Save battery** (16-bit FLAC at 44.1 or 48 kHz, in the same rate family as the
  original, with dither when going from 24 to 16 bit), **Leave it as it is** or **Remove from iPod**,
  each with a preview and the expected size. Music above 48 kHz or 16-bit makes the iPod convert while
  playing, which costs battery. **Lower quality to save battery…** on an album or the ticked songs
  rebuilds them from the ORIGINALS in your music folder (never from the copy on the iPod, never
  modifying the originals); songs whose original is not found are left alone. There is no Undo for
  conversions: the originals stay in your music folder, so you can re-sync or convert again.
- **Track order**: when TRACKNUMBER is missing or doubled, PodSync reads it from the file name
  (`001_`, `01 - `, `1-03`, `CD2 05`) when that is clear. The preview shows "Track number from file
  name: 001 → 1"; only the iPod copy is tagged. Albums already on the iPod get **Fix track order**
  (with undo).
- **Single songs**: tick songs in an album and press **Add N selected songs**. The album then shows
  "Partly on iPod (3 of 12 songs)"; the rest can be added later, without duplicates.

### Detected automatically

- **Music folders:** on the first start PodSync looks in the usual places (your system Music folder,
  Downloads, and the folders of Tidal, tidal-dl-ng, streamrip, Soulseek and Nicotine+), shows what it
  found with file counts, and lets you pick one or more. It never searches the whole disk. Chosen
  folders are watched: new albums appear as *New* without pressing Refresh.
- **The iPod:** PodSync notices it being plugged in or removed. On Linux it talks to udisks2 on the
  D-Bus (no `sudo`, no `pkexec`, never fsck or format) and only ever touches a USB drive whose vendor
  is "Apple" and whose model starts with "iPod" and whose music partition is clear. A connected but
  unmounted iPod shows "iPod found but not mounted" with a **Mount** button (and "Mount my iPod
  automatically", on by default). **Eject** unmounts without force and ejects; a busy iPod is
  reported and left alone, and remembers the one you used by its FireWire GUID or volume id.
  With several iPods you choose. Model and serial number are shown on the Device screen; the
  "RepriseOS extensions" check lists what your music needs and what is missing; songs whose extension is missing are marked.
- **When an iPod appears,** PodSync shows "N new albums ready to sync" with a **Sync** button, which
  opens the usual preview. Nothing is written until you press Sync there. On the Device screen you can
  switch on (both off by default) syncing new albums automatically and ejecting afterwards.
- You can always choose the music folders or the iPod folder by hand.

### What PodSync looks after

- One folder per album, with FAT32-safe names. Two albums with the same title by different
  artists get `<Album> (<Album artist>)`.
- A `cover.jpg` in each album folder: baseline JPEG, exactly 320×320, 4:2:0, 8-bit, no restart
  markers, no metadata except JFIF. It comes from a cover file next to the music or from the art in
  the files. See [docs/covers.md](docs/covers.md) for what is proven about covers and what is not.
- Albums the iPod would split because the songs disagree on ALBUM, ALBUMARTIST or COMPILATION.
- The limits of each format extension, taken from its README. A file the iPod would skip gets a
  warning; a file the iPod converts while playing (more battery) gets a notice.
- Formats that Folder Sync cannot read embedded art from (Opus, Vorbis, WavPack, WAV, AIFF) always
  get a `cover.jpg`, even with covers turned off. Without one the album shows no cover, and PodSync
  warns when it cannot find art anywhere in the folder.
- "Unsupported artwork index": the Device screen can rename `ArtworkDB` to `ArtworkDB.bak`,
  but only after you confirm. Covers of music that iTunes put on the iPod then disappear.
- Missing extensions: PodSync does not install them. Use the
  [RepriseOS Installer](https://github.com/RepriseOS/installer).

### Formats

The formats Folder Sync imports, and the extension in `/Reprise/Extensions` that plays them.
Without that extension a song stays at 0:00; the Device screen lists what your music needs.

| Files | Extension | Skipped by the iPod | Converted while playing |
| --- | --- | --- | --- |
| `.flac` | `flac.rvx` | > 2 channels, < 8 kHz or > 96 kHz, blocks > 16,384 samples, frames > 128 KB | > 48 kHz or > 16-bit |
| `.opus`, `.ogg`, `.oga` (Opus) | `opus.rvx` | > 2 channels, more than one stream (video) | |
| `.ogg`, `.oga` (Vorbis) | `vorbis.rvx` | > 2 channels, > 48 kHz | |
| `.wv` | `wavpack.rvx` | multichannel, < 8 kHz or > 96 kHz, high/extra-high modes it cannot decode | > 48 kHz, > 16-bit or float |
| `.wav`, `.aif`, `.aiff`, `.aifc`, `.afc` beyond CD format | `hires-wav.rvx` | > 2 channels, < 8 kHz or > 96 kHz | > 48 kHz, > 16-bit or float |
| `.mp3`, `.m4a`, `.m4b`, `.mp4`, CD-format WAV | none (Apple's player) | | |

All of them also need `codec.rvx` and `folder-sync.rvx`.

The Device screen lists each extension (Folder Sync, Codec, FLAC, Opus, Vorbis, WavPack, Hi-Res WAV/AIFF) as Installed or Missing, with what it is needed for. PodSync installs nothing; get extensions from [repriseos.com](https://repriseos.com). The `.rvx` file names above are the ones PodSync has used from the start; the RepriseOS extensions repository confirms the ids but not the file names.

To try a missing extension without touching your iPod, set `PODSYNC_SIMULATE_MISSING_EXTENSIONS=hires-wav,opus` (ids as above) before starting PodSync: only the detection pretends they are missing, and a yellow banner says so. `scripts/make-fake-ipod.sh [folder] [--without id,id]` builds a throw-away fake iPod folder you can open with **Choose iPod…**.

Existing files are never overwritten, and nothing is deleted without your confirmation.

### Files

| What | Linux | Windows |
| --- | --- | --- |
| Settings | `~/.config/podsync/settings.json` | `%APPDATA%\PodSync\settings.json` |
| Sync Log | `~/.local/share/podsync/logs/` | `%APPDATA%\PodSync\logs\` |
| Tag backups (for Undo) | `~/.local/share/podsync/tag-backups/` | `%APPDATA%\PodSync\tag-backups\` |
| Scan cache | `~/.cache/podsync/` | `%LOCALAPPDATA%\PodSync\` |

## Development

```sh
pnpm install
pnpm tauri dev        # the app with live reload
pnpm dev              # the screens in a browser, with demo data
pnpm test             # screen tests (vitest)
pnpm test:rust        # core tests on generated music files of every format and a fake iPod
pnpm typecheck && pnpm lint
```

- `core/`: all iPod and music logic, as a plain Rust library without Tauri, for a later CLI.
- `src-tauri/`: the Tauri commands. Long work runs in background tasks with progress events.
- `src/`: the React screens.

## Credits and license

PodSync reuses the design and parts of the code of the
[RepriseOS Installer](https://github.com/RepriseOS/installer), and is free software under the
GNU General Public License v3.0, like the installer. See [COPYING](COPYING). The PodSync icon is
drawn for PodSync (`assets/logo.svg`).

PodSync is an unofficial companion tool. It is not affiliated with or endorsed by the RepriseOS
project, and it works with RepriseOS and Folder Sync only. It was written by AI; see the note at
the top.

## Contributing

Bug reports and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for how to build
PodSync and what a good report or pull request looks like.
