# Contributing to PodSync

Thanks for helping. PodSync's code is written by AI and reviewed and tested by its maintainer on one
iPod Classic; bug reports with details are the most useful thing you can send.

## Ground rules

- PodSync **never** writes `iPod_Control/iTunes` (the iTunesDB) or the artwork database, never
  installs anything on the iPod, never changes the original files in the music folder, and never
  overwrites or deletes without a preview and a confirmation. A change that breaks one of these will
  not be merged.
- Everything the user sees, and everything in the repo, is in English.
- Do not put personal data (email addresses, paths with a user name, serial numbers) in issues,
  commits or code.

## Reporting a bug

Say what you did, what you expected and what happened. The Sync Log (footer of the app) and the
**Copy report** text of Cover Check contain only iPod-relative paths; remove anything personal before
you paste them. Say which iPod model, which RepriseOS extensions and which operating system.

## Building and testing

```sh
pnpm install
pnpm tauri dev          # the app
pnpm check              # typecheck, lint, screen tests and Rust tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
python3 -m unittest discover -s scripts
python3 scripts/version.py check
```

`core/` holds the iPod and music logic (no Tauri), `src-tauri/` the commands, `src/` the React
screens. New behaviour needs a test: Rust tests build fake iPods and music files, screen tests use
the demo backend in `src/dev/`.

## Commits and versions

Use short, clear commit messages (`feat:`, `fix:`, `docs:` …). The version lives only in `VERSION`;
change it with `python3 scripts/version.py set X.Y.Z` or `bump`, and add a `## [X.Y.Z]` section to
`CHANGELOG.md` before a release. Releases are made by the maintainer through the Release workflow.

## Licence

By contributing you agree that your work is licensed under the GPL-3.0, like the rest of PodSync.
