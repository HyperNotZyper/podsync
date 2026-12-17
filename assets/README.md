# Logo and icons

`logo.svg` is the single source of the PodSync icon: an iPod with a screen, two sync arrows and a
click wheel. It has no letters or text, and no metadata block. Everything else is generated from it:

| File | Used for | How |
| --- | --- | --- |
| `logo.png` (1024 px) | the README | `rsvg-convert -w 1024 -h 1024 assets/logo.svg -o assets/logo.png` |
| `../src-tauri/icons/*` | app and window icon, deb/rpm/AppImage/Windows installers, Arch package | `pnpm tauri icon assets/logo.png -o <tmp dir>`, then copy `32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.ico`, `icon.icns` into `src-tauri/icons/` |
| `../src-tauri/icons/48x48.png` | the deb/rpm/Arch packages | `rsvg-convert -w 48 -h 48 assets/logo.svg -o src-tauri/icons/48x48.png` |

The About window imports `logo.svg` directly. `tauri icon` also writes Android, iOS and
`Square*Logo.png` files; they are not used and are not copied.

## Switching between the logo and the alternative

`alternatives/` holds other designs, each as an SVG with a PNG preview:

- `logo-sync-note.svg` / `.png`: two round sync arrows around a music note, on the app's blue.

To use one: `cp assets/alternatives/logo-sync-note.svg assets/logo.svg`, then regenerate the files
in the table above. To go back, copy the other design over `logo.svg` the same way (keep a copy of
the design you replace in `alternatives/` first).
