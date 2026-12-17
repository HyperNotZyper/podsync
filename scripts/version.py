#!/usr/bin/env python3
"""One place for the version: the VERSION file in the repository root (X.Y.Z, no "v").

  version.py print              show VERSION
  version.py check              fail with a list when any file disagrees with VERSION
  version.py set X.Y.Z          write X.Y.Z to VERSION and every place that has the version
  version.py bump patch|minor|major

Places that carry the version (all written by set/bump, all compared by check):
  package.json, core/Cargo.toml, src-tauri/Cargo.toml, Cargo.lock (podsync, podsync-core),
  src-tauri/tauri.conf.json (deb, rpm, AppImage, Windows installers take it from there),
  packaging/arch/PKGBUILD (pkgver; pkgrel is put back to 1) and the version line under the title
  of README.md. The app shows the version from its own metadata (Tauri getVersion()).

Standard library only. `--root DIR` works on another copy of the tree (the tests use it).
"""
import argparse
import re
import sys
from pathlib import Path

SEMVER = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
ROOT = Path(__file__).resolve().parent.parent


class VersionError(Exception):
    pass


def parse(text: str) -> tuple[int, int, int]:
    m = SEMVER.match(text.strip())
    if not m:
        raise VersionError(f"{text.strip()!r} is not a valid X.Y.Z version (no leading v, no suffix)")
    return int(m[1]), int(m[2]), int(m[3])


def bumped(version: str, kind: str) -> str:
    major, minor, patch = parse(version)
    if kind == "major":
        return f"{major + 1}.0.0"
    if kind == "minor":
        return f"{major}.{minor + 1}.0"
    if kind == "patch":
        return f"{major}.{minor}.{patch + 1}"
    raise VersionError(f"unknown bump {kind!r}: use patch, minor or major")


def read_version(root: Path) -> str:
    f = root / "VERSION"
    if not f.is_file():
        raise VersionError("VERSION is missing")
    text = f.read_text()
    parse(text)
    return text.strip()


# Each place: (file, regex with groups (before)(version)(after), description). The first match of
# the regex is the version; Cargo.lock uses a package-specific pattern.
def _places(root: Path):
    return [
        ("package.json", r'(^  "version": ")([^"]+)(")', "package.json"),
        ("core/Cargo.toml", r'(?ms)(^\[package\].*?^version = ")([^"]+)(")', "core/Cargo.toml"),
        ("src-tauri/Cargo.toml", r'(?ms)(^\[package\].*?^version = ")([^"]+)(")', "src-tauri/Cargo.toml"),
        ("Cargo.lock", r'(name = "podsync"\nversion = ")([^"]+)(")', "Cargo.lock (podsync)"),
        ("Cargo.lock", r'(name = "podsync-core"\nversion = ")([^"]+)(")', "Cargo.lock (podsync-core)"),
        ("src-tauri/tauri.conf.json", r'(^  "version": ")([^"]+)(")', "src-tauri/tauri.conf.json"),
        ("packaging/arch/PKGBUILD", r"(^pkgver=)(\S+)()", "packaging/arch/PKGBUILD (pkgver)"),
        ("README.md", r"(<!-- version -->\*\*v)([^*]+)(\*\*<!-- /version -->)", "README.md (version line)"),
    ]


def found(root: Path) -> list[tuple[str, str | None]]:
    """(description, version found or None when the place is missing)."""
    out = []
    for rel, pattern, desc in _places(root):
        path = root / rel
        if not path.is_file():
            out.append((desc, None))
            continue
        m = re.search(pattern, path.read_text(), re.M)
        out.append((desc, m[2] if m else None))
    return out


def check(root: Path) -> list[str]:
    """Problems, one line each; empty when everything follows VERSION."""
    try:
        want = read_version(root)
    except VersionError as e:
        return [f"VERSION: {e}"]
    problems = []
    for desc, have in found(root):
        if have is None:
            problems.append(f"{desc}: version not found")
        elif have != want:
            problems.append(f"{desc}: {have} (VERSION says {want})")
    pk = root / "packaging/arch/PKGBUILD"
    if pk.is_file() and not re.search(r"^pkgrel=1$", pk.read_text(), re.M):
        problems.append("packaging/arch/PKGBUILD (pkgrel): not 1")
    return problems


def set_version(root: Path, version: str) -> list[str]:
    """Writes the version everywhere; returns the files changed."""
    parse(version)
    changed = []
    texts: dict[str, str] = {}
    for rel, pattern, desc in _places(root):
        path = root / rel
        if not path.is_file():
            raise VersionError(f"{rel} is missing, cannot set the version there")
        text = texts.get(rel, path.read_text())
        new, n = re.subn(pattern, lambda m: m[1] + version + m[3], text, count=1, flags=re.M)
        if n != 1:
            raise VersionError(f"{desc}: no version found to replace")
        texts[rel] = new
    pk = "packaging/arch/PKGBUILD"
    texts[pk] = re.sub(r"^pkgrel=.*$", "pkgrel=1", texts[pk], flags=re.M)
    for rel, text in texts.items():
        path = root / rel
        if path.read_text() != text:
            path.write_text(text)
            changed.append(rel)
    v = root / "VERSION"
    if not v.is_file() or v.read_text() != version + "\n":
        v.write_text(version + "\n")
        changed.append("VERSION")
    return changed


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", type=Path, default=ROOT)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("print")
    sub.add_parser("check")
    s = sub.add_parser("set")
    s.add_argument("version")
    b = sub.add_parser("bump")
    b.add_argument("kind", choices=["patch", "minor", "major"])
    args = ap.parse_args(argv)
    root = args.root
    try:
        if args.cmd == "print":
            print(read_version(root))
        elif args.cmd == "check":
            problems = check(root)
            if problems:
                print("The version is not the same everywhere:", file=sys.stderr)
                for p in problems:
                    print(f"  - {p}", file=sys.stderr)
                print("Fix with: python3 scripts/version.py set $(cat VERSION)", file=sys.stderr)
                return 1
            print(f"OK: every place says {read_version(root)}")
        elif args.cmd == "set":
            for rel in set_version(root, args.version):
                print(f"updated {rel}")
            print(args.version)
        else:
            new = bumped(read_version(root), args.kind)
            for rel in set_version(root, new):
                print(f"updated {rel}")
            print(new)
    except VersionError as e:
        print(f"error: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
