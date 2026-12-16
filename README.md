# PodSync

PodSync puts music on an iPod Classic that runs RepriseOS with the **Codec** and **Folder Sync**
extensions, plus the format extensions your music needs (see below). It copies albums from your music folder into `/Music/<Album>/` on the
iPod, writes a cover the iPod can show, fixes tags that would split an album, and ejects the iPod
safely so Folder Sync can import the music.

PodSync never touches `iPod_Control/iTunes` and never builds an iTunesDB: Folder Sync does that
from `/Music` when you eject, or when you choose Settings › Folder Sync on the iPod.

## Installeren

Download the file for your system from the [Releases page](https://github.com/HyperNotZyper/podsync/releases).

| System | File | Install |
| --- | --- | --- |
| Windows | `.exe` (installer) or `.msi` | Double-click it. |
| Debian / Ubuntu | `podsync_*.deb` | `sudo apt install ./podsync_*.deb` |
| Fedora | `podsync-*.rpm` | `sudo dnf install ./podsync-*.rpm` |
| Arch / CachyOS | `podsync-*.pkg.tar.zst` | `sudo pacman -U podsync-*.pkg.tar.zst` |
| Any Linux | `.AppImage` | `chmod +x PodSync*.AppImage && ./PodSync*.AppImage` |

The packages install the program, the menu entry (`podsync.desktop`) and the icon, so KDE and GNOME
show PodSync with its own icon. Remove it with `sudo apt remove podsync`, `sudo dnf remove podsync`
or `sudo pacman -R podsync`. On Linux, `udisks2` is used to mount and eject the iPod.

### Build it yourself

On Arch / CachyOS, from a checkout:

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
bundler's `strip` does not understand Arch's newer binaries. Pushing a tag `vX.Y.Z` builds all of
them (and the Arch package) in GitHub Actions and attaches them to a draft release.

## Releases en versies

Downloads staan op de [Releases page](https://github.com/HyperNotZyper/podsync/releases): per
release de `.exe` en `.msi` (Windows), `.deb`, `.rpm`, `.AppImage`, het Arch-pakket
`.pkg.tar.zst` en een `SHA256SUMS`-bestand (`sha256sum -c SHA256SUMS`).

Releases gaan automatisch. Bij elke push naar `main` leest de workflow `release.yml` de commit-berichten
sinds de laatste tag (Conventional Commits) en kiest de volgende versie:

| Commit | Versie | Voorbeeld |
| --- | --- | --- |
| `fix: ...` | patch (0.1.0 → 0.1.1) | `fix: skip files Folder Sync cannot read` |
| `feat: ...` | minor (0.1.1 → 0.2.0) | `feat(sync): sync several music folders` |
| `feat!: ...`, `fix!: ...` of een regel `BREAKING CHANGE: ...` in de tekst | major (0.2.0 → 1.0.0) | `feat!: new settings file` |
| `docs:`, `chore:`, `ci:`, `test:`, `refactor:`, zonder prefix | geen release | `docs: update the README` |

Zijn er sinds de tag alleen commits uit de laatste rij, dan stopt de workflow netjes. De allereerste
release is `v0.1.0`. De workflow test eerst, bouwt dan op Linux en Windows en in een Arch-container,
en pas als alles gelukt is zet hij de versie in `package.json`, `Cargo.toml` (twee), `Cargo.lock`,
`tauri.conf.json` en de PKGBUILD, commit dat als `chore(release): vX.Y.Z [skip ci]`, zet de tag en maakt
de GitHub Release met release notes (per `feat`/`fix`) en alle bestanden.

Handmatig: Actions → Release → *Run workflow*. Met *dry run* aan (de standaard) laat hij alleen zien
welke versie er zou komen; met *bump* kun je patch, minor of major afdwingen. Automatische releases
bij een push staan alleen aan als de repository-variabele `RELEASES_ENABLED` op `true` staat
(Settings → Secrets and variables → Actions → Variables); een eigen secret is niet nodig.

Het Arch-pakket installeer je met:

```sh
sudo pacman -U podsync-*.pkg.tar.zst
```

## Using it

- **Sync Music**: browse your music folder, press **Add** on albums and then **Sync**. You first
  see a preview of every copy, cover and tag change; nothing is written before you confirm.
  Each copy is checked against the original (size and SHA-256). **Cancel** stops the sync and
  removes the file being written.
- **Library**: what is on the iPod. Edit tags, merge a split album into one, choose another
  cover or remove an album. Every tag change is backed up first and can be undone.
- **Device**: storage and health checks with a fix for each problem, and **Eject safely**.

Plug in the iPod and open it once in Dolphin, so it is mounted. PodSync notices it on its own.
You can also choose the iPod folder by hand.

### What PodSync looks after

- One folder per album, with FAT32-safe names. Two albums with the same title by different
  artists get `<Album> (<Album artist>)`.
- A `cover.jpg` in each album folder: baseline JPEG, at most 320×320, 4:2:0, no metadata.
  It comes from a cover file next to the music or from the art in the files.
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

Existing files are never overwritten, and nothing is deleted without your confirmation.

### Files

| What | Where |
| --- | --- |
| Settings | `~/.config/podsync/settings.json` |
| Sync Log | `~/.local/share/podsync/logs/` |
| Tag backups (for Undo) | `~/.local/share/podsync/tag-backups/` |
| Scan cache | `~/.cache/podsync/` |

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
GNU General Public License v3.0, like the installer. See [COPYING](COPYING).
PodSync is not part of RepriseOS. The icons are drawn for PodSync.
