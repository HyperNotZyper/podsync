# Logos and icons

`logo.svg` is the single source of the PodSync icon (an iPod, sync arrows and the "R" taken from the
RepriseOS Installer). The About window imports it directly. The other files are made from it:

| File | Used for |
| --- | --- |
| `logo.png` | the README |
| `../src-tauri/icons/*` | the app icon, the deb/rpm/AppImage/Windows installers, the Arch package (made with `pnpm tauri icon assets/logo.png`; the 16–48 px sizes use a version without the "R", which is unreadable that small) |
| `repriseos-logo.png` | the "Made for RepriseOS" section of the README |

To replace the "R": edit `logo.svg`, export `logo.png`, run `pnpm tauri icon assets/logo.png`, then
put back the small-size icons without the "R" (see `PROGRESS.md`, Task 5), and replace
`repriseos-logo.png`.
