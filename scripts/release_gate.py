#!/usr/bin/env python3
"""Checks the release workflow runs before it builds anything (standard library only).

  release_gate.py gate VERSION [--changelog CHANGELOG.md] [--tags-from-git]
      Fails with a clear message when the tag vVERSION exists, VERSION is not higher than the
      newest vX.Y.Z tag, or CHANGELOG.md has no "## [VERSION]" section.
  release_gate.py notes VERSION [--changelog CHANGELOG.md]
      Prints the CHANGELOG section of VERSION (the release notes).
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

TAG = re.compile(r"^v(\d+)\.(\d+)\.(\d+)$")


def key(version: str):
    return tuple(int(x) for x in version.split("."))


def newest_tag(tags):
    versions = [key("{}.{}.{}".format(*m.groups())) for t in tags if (m := TAG.match(t.strip()))]
    return max(versions) if versions else None


def changelog_section(text: str, version: str):
    """The body of "## [VERSION]" up to the next "## [", or None when there is no such section."""
    m = re.search(rf"^## \[{re.escape(version)}\][^\n]*\n(.*?)(?=^## \[|\Z)", text, re.M | re.S)
    return m[1].strip() if m else None


def gate(version: str, tags, changelog: str) -> list[str]:
    problems = []
    if f"v{version}" in {t.strip() for t in tags}:
        problems.append(f"The tag v{version} already exists. Bump the version (VERSION) first.")
    newest = newest_tag(tags)
    if newest is not None and key(version) <= newest:
        problems.append(
            f"VERSION {version} is not higher than the newest tag v{'.'.join(map(str, newest))}."
        )
    section = changelog_section(changelog, version)
    if section is None:
        problems.append(f"CHANGELOG.md has no section '## [{version}]'. Write the release notes first.")
    elif not section:
        problems.append(f"The CHANGELOG.md section '## [{version}]' is empty.")
    return problems


def git_tags() -> list[str]:
    out = subprocess.run(["git", "tag", "--list", "v*"], capture_output=True, text=True, check=True)
    return out.stdout.split()


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    g = sub.add_parser("gate")
    g.add_argument("version")
    g.add_argument("--changelog", type=Path, default=Path("CHANGELOG.md"))
    g.add_argument("--tags", nargs="*", help="tags to use instead of `git tag` (for tests)")
    n = sub.add_parser("notes")
    n.add_argument("version")
    n.add_argument("--changelog", type=Path, default=Path("CHANGELOG.md"))
    args = ap.parse_args(argv)
    text = args.changelog.read_text() if args.changelog.is_file() else ""
    if args.cmd == "gate":
        problems = gate(args.version, args.tags if args.tags is not None else git_tags(), text)
        for p in problems:
            print(f"::error::{p}" if "GITHUB_ACTIONS" in __import__("os").environ else f"error: {p}")
        return 1 if problems else 0
    section = changelog_section(text, args.version)
    if not section:
        print(f"error: no CHANGELOG section for {args.version}", file=sys.stderr)
        return 1
    print(section)
    return 0


if __name__ == "__main__":
    sys.exit(main())
