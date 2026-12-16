# PodSync — progress

## Task 1: window and style equal to the RepriseOS Installer

Reference: github.com/RepriseOS/installer at 044dfbc (16 Dec 2026).

- [x] a) Opaque window: `transparent: false`; html, body and #root get an opaque surface + stage
      gradient in index.html (before React) and in App.css. In a capture of the real window the
      content's alpha is 1 everywhere; see-through was not reproducible here.
- [x] b) Window settings from the installer: 1600×900, min 800×640, preventOverflow 96×128, centered
- [x] c) Title bar: the installer's native GTK header bar (see findings), no web-drawn title bar
- [x] d) Own app icon (vinyl record with sync arrows on a blue tile), all sizes regenerated
- [x] e) Home: markup was already identical to MainScreen/ChoiceButton; the SVGs filled less of
      their 65px box. New icons in the installer's style, no note glyph or iPod/Apple look:
      Sync Music (record + blue arrow), Library (album sleeves), Device (eject button + check)
- [x] f) Footer: CSS and markup were already identical
- [x] Compared with the installer: same title-bar, content size 1600×853, same positions of title,
      icons, labels and footer, same text weight

### Findings

- **Title bar (c).** The installer is started as an AppImage and is built with Tauri 2.11.5 / tao 0.35.3.
  On Wayland tao 0.35 puts a native GTK `HeaderBar` on every window (`WlHeader::setup`: centered bold
  title, no icon, buttons `menu:minimize,maximize,close`) and so asks KWin for client-side decorations
  (`org_kde_kwin_server_decoration.request_mode(1)`, seen with `WAYLAND_DEBUG=1`). PodSync uses tao 0.38,
  which dropped that header bar, so KWin draws its Breeze frame with icon and left title (`request_mode(2)`).
  How PodSync is started (binary or AppImage) does not matter: both ask for mode 2. The installer's
  AppImage also sets `GTK_THEME=Adwaita:dark`, which gives the header bar its Adwaita look.
  Fix in `src-tauri/src/linux_window.rs`: the window starts hidden, gets tao 0.35's header bar, then
  shows; GTK_THEME defaults to Adwaita in the desktop's light/dark variant, as the AppImage hook does.
- **Window height.** In the installer the 900 px include the 47 px header bar (content 853 px); GTK
  added it on top for PodSync. The header height is now taken off the default size.
- **Text weight.** Same CSS, but the installer's older WebKit draws `font-medium` (500) with Segoe UI
  Semibold, newer WebKit with Regular. App.css now names the Segoe UI faces per weight.
- **Window icon.** On Wayland KDE takes the icon from the .desktop file named after the app id
  (`podsync`). Without `scripts/install.sh` it shows a generic icon.

## Task 2: other RepriseOS codecs

Reference: github.com/RepriseOS/extensions at 6e9d2a6. Limits and extensions come from those files.

- [x] Read Folder Sync (audio_tags.h, libsync.c, covers.c), codec README "For sync tools", README and
      manifest.toml of flac, opus, vorbis, wavpack, hires-wav
- [x] All Folder Sync formats in scan, sync and the library: .flac .mp3 .m4a .m4b .mp4 .opus .ogg .oga
      .wv .wav .aif .aiff .aifc .afc (`core/src/playback.rs`). .aac/.alac are no longer scanned.
- [x] cover.jpg always written for Opus, Vorbis, WavPack, WAV and AIFF albums (also with covers off),
      from a cover file or the art in any file of the folder; warning in the library, the sync plan
      and the Device covers check when there is no art anywhere
- [x] Per-format warnings from the READMEs (skipped: warning; converted while playing: notice), with
      the formats' own headers read the way the extensions read them (FLAC STREAMINFO, WavPack first
      block, WAV fmt, AIFF COMM)
- [x] Device: "RepriseOS extensions" check lists codec, folder-sync and each format extension the
      music on the iPod or in the music folder needs, with song counts and the 0:00 warning; nothing
      is installed, it points to the RepriseOS Installer
- [x] Tests: `core/tests/formats.rs` (8 tests, generated Opus/Vorbis/WavPack/WAV/AIFF files) for every
      format, cover extraction from Opus and WavPack, the per-format warnings, the extension check
- [x] Frontend types (`needs`, `codecProblems`, new issue kinds); song table shows the extension a file
      plays with; README lists formats and extensions
- [x] Opus: files with more than one stream (video) are skipped, as the opus README says
- [x] Release build made; all checks green (Rust 68 tests, clippy, typecheck, Biome, 16 screen tests). The Device screen was not re-checked in the running app

### Findings

- Folder Sync reads embedded art only from FLAC, MP3, M4A and M4B (not .mp4). For every other format
  the album folder needs a cover file.
- Folder Sync accepts COVER/FOLDER/FRONT/ALBUMART in .jpg and .png (COVER also .jpeg), any case, and
  takes the first non-empty one in byte order of the names. It decodes PNG; a progressive JPEG is
  shown at 1/8 scale (blurred). PodSync's checks now follow that.
- WAV in CD format (16-bit or less, stereo or mono, 8–48 kHz, plain PCM) is played by Apple's player;
  anything else needs hires-wav. AIFF-C types other than NONE/sowt/fl32/fl64 go to Apple's player.
- lofty knows no `.oga` and reads Opus in `.ogg` as Vorbis by extension: PodSync now detects the
  format from the file's contents.
- lofty leaves APE (WavPack) pictures out of its generic tag: PodSync decodes the "Cover Art" items
  itself. Editing tags keeps the cover (tested).

## Step 0: Device screen in the running app

- [x] Started the release build with a fake iPod (scratch XDG dirs, WebKitWebDriver), opened Device,
      took a screenshot: card, capacity bar, checks, footer all render; extension check reads
      "Everything your music needs is in /Reprise/Extensions: Folder Sync."

## Task 3: builds and installers

Reference: github.com/RepriseOS/installer (`bundle` in tauri.conf.json, release.yml).

- [x] a) Bundle targets deb, rpm, appimage, nsis, msi (`bundle.targets`; the installer's own
      workflow also picks per platform with `--bundles`). Dependencies as the installer has them:
      rpm `webkit2gtk4.1` + `gtk3`; deb gets `libwebkit2gtk-4.1-0` + `libgtk-3-0` from Tauri itself
      (listing them again made duplicates). `udisks2` is recommended. `icons/icon.ico` exists
      (6 sizes, regenerated with the new icon).
- [x] b) .desktop and icon in every package. Finding: Tauri named the package `pod-sync` and the
      menu file `PodSync.desktop`, but KDE on Wayland looks for `podsync.desktop` (the app id).
      Fix: `src-tauri/tauri.linux.conf.json` sets productName `podsync` on Linux only (Windows keeps
      "PodSync"), and `packaging/podsync.desktop` is the desktop template of deb and rpm. Result:
      `/usr/share/applications/podsync.desktop` and icons 32/64/128/256 in hicolor, checked by
      unpacking the deb and rpm. The Arch package gets the same from the PKGBUILD.
- [x] c) The GTK header bar was already Linux-only (`cfg(target_os = "linux")`, gtk is a Linux-only
      dependency); Windows gets the normal window frame.
- [x] d) Windows in the core (cannot be compiled here: no Windows target on this machine; it is
      written against windows-sys 0.61.2 whose function signatures I read, and test.yml builds and
      tests it on windows-latest):
      drive letters (removable and fixed drives with an iPod_Control folder); eject through the
      volume IOCTLs (flush, lock, dismount, eject), which is what Safely Remove does, not udisksctl;
      free space via GetDiskFreeSpaceExW; `\\?\` long paths for reading music and copying;
      no-replace rename via MoveFileExW; Windows device names (CON, NUL, COM1…) get an underscore;
      settings and logs in %APPDATA%\PodSync, scan cache in %LOCALAPPDATA%\PodSync; music folder from
      the Music known folder. libc is Unix-only now. The fake-iPod tests use only portable calls.
- [x] e) packaging/arch/PKGBUILD (package `podsync`): builds with pnpm and cargo, installs binary,
      .desktop, icons and COPYING. From a checkout the checkout is the source; elsewhere it
      downloads the tag archive (AUR-ready; set `url` and run `updpkgsums`). Not published.
- [x] f) .github/workflows/release.yml (tag vX.Y.Z: ubuntu-22.04 deb/rpm/AppImage, windows-latest
      nsis/msi, archlinux container for the .pkg.tar.zst, all on one draft release) and test.yml
      (every push: typecheck, Biome, Vitest, cargo test and clippy on ubuntu-22.04 and windows-latest)
- [x] g) README "Install" section per platform
- [x] h) Local Linux build done (see "Built files" below)

## Task 4: automatic detection

- [x] Music folders: `core/src/discover.rs` looks only at XDG_MUSIC_DIR (user-dirs.dirs) or the Music
      known folder, ~/Music, the Downloads folder and the folders of Tidal, tidal-dl-ng, streamrip,
      Qobuz, Soulseek and Nicotine+ below them and in the home folder (depth 8, 50 000 entries,
      1.5 s per folder). First start shows what was found with file counts and sizes; several
      folders can be chosen and scanned together (nested ones are not scanned twice; a missing
      one is reported and skipped). Old `sourceDir` settings move into `sourceDirs`.
- [x] Watcher (notify): changes in the chosen folders rescan quietly after 2 s of quiet, new albums
      show up as New; paused while the window has no focus (one rescan when it returns); a folder
      that disappears (unplugged drive) or returns is noticed.
- [x] iPod: polling of mounts / drive letters (about 1.5 s); a connected but unmounted iPod (Apple
      vendor or iPod model, from lsblk) is mounted with udisksctl, once per plug-in, with a visible
      message when it fails; an iPod that was ejected is not mounted again.
- [x] Several iPods: a chooser; the choice is remembered by FireWire GUID (SysInfo) or volume id,
      not by path.
- [x] SysInfo / SysInfoExtended: model number, serial, GUID, AudioCodecs; known iPod classic model
      numbers get their name. Shown on the Device screen and in the sidebar.
- [x] Extensions found in /Reprise/Extensions are listed on the Device card; songs whose extension
      the iPod lacks are marked in the song table.
- [x] On plug-in: scan, then a notice "N new albums ready to sync" with Sync (opens the sync preview;
      nothing is written before Sync there). Option "Sync new albums automatically" (off) and
      "Then eject the iPod safely" (off, only with the first) on the Device screen; only for an iPod
      that was plugged in while the app was open, and only for new albums without warnings.
- [x] Tests: Rust 74 (discovery, SysInfo, lsblk parsing, several folders, settings migration, device
      id/model/extensions), Vitest 30 (notice, plug/unplug, auto sync and eject on/off, several
      iPods and the remembered id, mount failure, first-start folder choice, watcher rescan,
      playability marker)
- [x] Checked in the running app (debug build, fake iPod with SysInfo, scratch HOME): first-start
      folder sheet with counts; model, serial and extensions on the Device card; a new album added
      while the app is focused showed up by itself ("3 new albums ready to sync", no Refresh);
      while unfocused the watcher waits and logs it. Bug found and fixed there: music chosen after
      the iPod was already connected never produced the notice.
      Not checked for real: plugging in a physical iPod (mounting with udisksctl, unplug), because
      no iPod is attached to this machine; the lsblk parsing and mount flow are unit-tested only.

## Built files (Linux, 16 Dec 2026)

In `dist-packages/` (copies; originals under `target/release/bundle/` and `packaging/arch/`):
podsync_0.1.0_amd64.deb, podsync-0.1.0-1.x86_64.rpm, podsync_0.1.0_amd64.AppImage,
podsync-0.1.0-1-x86_64.pkg.tar.zst. `makepkg -f` built the Arch package; it was not installed (that
needs sudo). Windows installers (.exe, .msi) were not built: they need a Windows machine or the
release workflow.

## GitHub

- [x] Private repo https://github.com/HyperNotZyper/podsync, pushed; test.yml green on ubuntu-22.04
      and windows-latest. Found by the Windows run: pnpm version missing in CI (packageManager now
      set), CRLF checkouts (.gitattributes), a flaky Device test, iPod-relative paths with
      backslashes (real bug, fixed with `paths::slashed`), a clippy lint. No release or tag yet.
- [ ] `updpkgsums` needs the tag v0.1.0 to exist

## Automatic releases

- [x] `scripts/release_tools.py`: next version from Conventional Commits since the latest vX.Y.Z tag
      (fix = patch, feat = minor, `!` or BREAKING CHANGE = major, the rest no release; no tag = 0.1.0),
      grouped release notes, and `set-version` for package.json, both Cargo.toml, tauri.conf.json,
      Cargo.lock and the PKGBUILD (pkgrel back to 1). 11 unit tests (`scripts/test_release_tools.py`,
      also run by test.yml), including real git repos with tags.
- [x] The footer, About and the demo backend read the version from package.json
      (`src/lib/version.ts`), so nothing else is hardcoded.
- [x] `.github/workflows/release.yml`: one run does plan, tests (test.yml as a reusable workflow),
      builds (Linux deb/rpm/AppImage, Windows nsis/msi, Arch container), then release commit, tag,
      and the GitHub Release with notes, all files and SHA256SUMS. `contents: write` only, no secrets.
      Manual run with bump (auto/patch/minor/major) and dry run (default on).
- Design choices to know:
  - The version is bumped in each build job from the same commit, and the release commit + tag are
    only pushed after every build succeeded (the order in the request was commit, tag, build). A
    failed build therefore leaves no stray tag; main moving on during the build fails the push
    before anything is tagged. The v0.1.0 tag lands on the current commit with no release commit,
    since the version is already 0.1.0.
  - Pushes to main only release when the repository variable RELEASES_ENABLED is `true`, so adding
    the workflow does not release by itself. test.yml skips main pushes (release.yml runs it).
- [ ] Dry run on GitHub, then the first real run for v0.1.0 (waiting for approval)

## Task 5: icon, README, English, public-ready

- [x] Icon: `assets/logo.png` / `assets/logo.svg` (iPod, sync arrows, the "R" from the RepriseOS
      Installer) replaces the old icon in `src-tauri/icons` (generated with `pnpm tauri icon`),
      the About page, README, deb/rpm/PKGBUILD/install.sh. Checked at 32 and 48 px: the R turns into
      a blob, so 16/24/32/48 px use the version without the R and 64 px and up keep it
      (icon.ico mixes both). Home does not show an app icon, to stay identical to the Installer.
- [x] `assets/repriseos-logo.png` fetched from the RepriseOS Installer repo (used in the README).
- [x] README: logo, AI note, "Made for RepriseOS" (unofficial, not affiliated, RepriseOS only),
      credits. About page has the same notice plus the AI remark (covered in tests/home.test.tsx).
- [x] Everything in the repo is English (README, UI, errors, comments, tests, demo data).
- [x] Public-readiness: full git history searched for personal paths, email addresses, device
      names and tokens: nothing found. SECURITY.md and issue templates added. COPYING is GPL-3.0.
- [ ] The repository is still private; no release and no tag exist.

## Task 6: status per point (nothing committed yet, nothing pushed)

Legend: done = implemented, tested and seen in the running app; partial = something still open.

1. **Window (system title bar)**: done on KDE Wayland. Own GTK header bar removed; the frame is drawn
   by KDE (title "PodSync", three buttons side by side). Checked through KWin: maximize, restore,
   minimize, move work; minimum 800x640 is enforced; Device screen heading and scrolling are fine at
   800x640. Not tested: GNOME, Windows (unchanged code path).
2. **Quality always shown**: done (chips, song table, dialog, sync preview; mixed albums give
   "Mixed quality" or a range with a tooltip). Vitest `tests/quality.test.ts`.
3. **Warning + downsample**: done. Pure-Rust converter, verified re-decode, cancel, dialog, progress,
   settings on the Device screen, "Convert" / "Remove from iPod" fixes. Run in the real app with a
   24-bit/192 kHz album and a 6-channel file: outputs 24-bit/96 kHz and stereo, `flac -t` passes,
   originals untouched. Found and fixed one bug there (the preview did not follow the choice).
   Partial: the conversion progress and the Device-screen fixes are covered by core tests but were not
   driven through the UI; no Vitest for the dialog yet. Not tested: real iPod playback.
4. **Extensions**: done. Long text removed from the Device card; detection reads /Reprise/Extensions
   (health check and the sync warning share it).
5. **Track order from file name**: done in core and in the sync preview/copies (seen in the app:
   "Track number from file name: 001 → 1", iPod copy tagged, original untouched). Partial: the
   Library "Fix track order" button was not driven through the UI.
6. **Add individual songs**: partial. Core tests cover add part, add the rest, no duplicates; the UI
   ("Add N selected songs", "Partly on iPod") is written but not yet seen in the running app.
7. **Requirements / install**: done (not run on Windows). README "Requirements" and "First run",
   PKGBUILD, deb/rpm depends, install.sh message, test.yml and release.yml use the same list
   (udisks2 is now a dependency, libayatana-appindicator added to the build lists).
8. **Delivery**: checks green: cargo test --workspace, clippy, typecheck, Biome, Vitest (36), Python
   (11). Waiting: your review of the screenshots and the diff before any commit.

## Task 7: progress, ETA, Cancel, faster tag writes, Fix dialog

| Item | Status |
| --- | --- |
| Progress "Saving n of m songs…" for every write on the iPod | Done |
| ETA from written bytes (moving average; "Estimating…" first), shared by sync, convert, tags and Fix | Done |
| Cancel restores the file in progress; finished files stay and can be undone | Done |
| Sync Log: one line per file (changes, time, in place or whole file) | Done |
| Faster FLAC tag writes (in place via PADDING, iPod copies only) | Done; measured 211 MB → 0.2 MB written for 22 files on local disk; USB speed not measured |
| Fix dialog with per-problem preview, choices, summary, Undo | Done |
| Album detail shows the iPod copy; screens refresh after every write; scans de-duplicated | Done |

Not improved: MP3/M4A/Opus tags still use a normal full write; FLAC files without enough padding are rewritten once, then keep 16 KiB padding; real USB timing and Windows were not tested.
