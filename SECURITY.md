# Security policy

## Supported versions

PodSync is a young project. Only the latest release (or the `main` branch before the first
release) receives fixes.

## Reporting a vulnerability

Please do not open a public issue for security problems. Use GitHub's private reporting instead:
**Security → Report a vulnerability** on this repository. Describe what you found, how to
reproduce it and which version you used. You will get a reply as soon as possible.

## Scope notes

- PodSync only writes files, folders and covers to the iPod's `Music` folder and never touches
  `iPod_Control/iTunes`.
- It never overwrites or deletes files without confirmation.
- It makes no network connections of its own.
