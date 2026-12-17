# Logo and icons

`logo.svg` is the single source of the PodSync icon: two round arrows (sync) around a music note, on
the accent blue of the app (`--color-accent` in `src/App.css`). It has no letters and is drawn for
PodSync. The other files are generated from it:

| File | Used for | How |
| --- | --- | --- |
| `logo.png` (1024 px) | the README | `rsvg-convert -w 1024 -h 1024 assets/logo.svg -o assets/logo.png` |
| `../src-tauri/icons/*` | app and window icon, deb/rpm/AppImage/Windows installers, Arch package | `pnpm tauri icon assets/logo.png -o <tmp dir>`, then copy `32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico`, `icon.icns` into `src-tauri/icons/` |
| `../src-tauri/icons/48x48.png` | the deb/rpm/Arch packages | `rsvg-convert -w 48 -h 48 assets/logo.svg -o src-tauri/icons/48x48.png` |

The About window imports `logo.svg` directly. `tauri icon` also writes Android, iOS and
`Square*Logo.png` files; they are not used and are not copied.
