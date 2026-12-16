#!/usr/bin/env python3
"""Release helpers for the release workflow (standard library only).

  plan [--force auto|patch|minor|major] [--notes FILE]
      Works out the next version from the Conventional Commits since the latest vX.Y.Z tag and
      prints it as JSON (also to $GITHUB_OUTPUT and $GITHUB_STEP_SUMMARY when set).
  set-version X.Y.Z
      Writes the version into package.json, the two Cargo.toml files, tauri.conf.json, Cargo.lock
      and packaging/arch/PKGBUILD (pkgrel back to 1).

Rules: "fix:" is a patch, "feat:" a minor, "feat!:" / "fix!:" or a "BREAKING CHANGE:" footer a major.
Other commits (docs, chore, ci, ...) do not make a release. With no tag yet the first release is
0.1.0. Only the commit history is read; nothing is pushed here.
"""
import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

FIRST_VERSION = "0.1.0"
SUBJECT = re.compile(r"^(?P<type>[A-Za-z]+)(?:\((?P<scope>[^)]*)\))?(?P<bang>!)?: (?P<desc>.+)$")
BREAKING_FOOTER = re.compile(r"^BREAKING[ -]CHANGE: ", re.MULTILINE)
LEVELS = ["patch", "minor", "major"]


def parse_commit(subject: str, body: str = "") -> dict:
    """The Conventional Commit fields of a message; type is None when it is not one."""
    m = SUBJECT.match(subject.strip())
    breaking = bool(BREAKING_FOOTER.search(body))
    if not m:
        return {"type": None, "scope": None, "desc": subject.strip(), "breaking": breaking}
    return {
        "type": m["type"].lower(),
        "scope": m["scope"],
        "desc": m["desc"].strip(),
        "breaking": breaking or bool(m["bang"]),
    }


def bump_level(commits: list[dict]) -> str | None:
    """The biggest bump the commits ask for, or None when nothing is releasable."""
    level = None
    for c in commits:
        if c["breaking"]:
            return "major"
        if c["type"] == "feat":
            level = "minor"
        elif c["type"] == "fix" and level is None:
            level = "patch"
    return level


def bump(version: str, level: str) -> str:
    major, minor, patch = (int(x) for x in version.split("."))
    if level == "major":
        return f"{major + 1}.0.0"
    if level == "minor":
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch + 1}"


def release_notes(commits: list[dict], version: str, first: bool = False) -> str:
    """Markdown notes grouped by breaking changes, features and fixes."""
    groups = [
        ("Breaking changes", [c for c in commits if c["breaking"]]),
        ("Features", [c for c in commits if c["type"] == "feat" and not c["breaking"]]),
        ("Bug fixes", [c for c in commits if c["type"] == "fix" and not c["breaking"]]),
    ]
    lines = []
    for title, items in groups:
        if not items:
            continue
        lines.append(f"### {title}\n")
        for c in items:
            scope = f"**{c['scope']}:** " if c["scope"] else ""
            lines.append(f"- {scope}{c['desc']}")
        lines.append("")
    if not lines:
        lines = ["First release of PodSync.\n"] if first else ["No user-facing changes.\n"]
    return f"## PodSync {version}\n\n" + "\n".join(lines).rstrip() + "\n"


def git(*args: str, cwd: Path | None = None) -> str:
    return subprocess.run(
        ["git", *args], cwd=cwd, check=True, capture_output=True, text=True
    ).stdout.strip()


def latest_tag(cwd: Path | None = None) -> str | None:
    try:
        tag = git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*.[0-9]*.[0-9]*", cwd=cwd)
    except subprocess.CalledProcessError:
        return None
    return tag if re.fullmatch(r"v\d+\.\d+\.\d+", tag) else None


def commits_since(tag: str | None, cwd: Path | None = None) -> list[dict]:
    rng = f"{tag}..HEAD" if tag else "HEAD"
    raw = git("log", rng, "--format=%H%x1f%s%x1f%b%x1e", cwd=cwd)
    out = []
    for record in raw.split("\x1e"):
        record = record.strip("\n")
        if not record:
            continue
        sha, subject, body = (record.split("\x1f") + ["", ""])[:3]
        out.append({"sha": sha, **parse_commit(subject, body)})
    return out


def plan(force: str = "auto", cwd: Path | None = None) -> dict:
    tag = latest_tag(cwd)
    commits = commits_since(tag, cwd)
    head = git("rev-parse", "HEAD", cwd=cwd)
    result = {"sha": head, "last_tag": tag, "commits": len(commits), "release": False}
    if tag is None:
        version, level, first = FIRST_VERSION, "initial", True
    else:
        if not commits:
            return {**result, "reason": f"No commits since {tag}.", "notes": ""}
        asked = bump_level(commits)
        level = force if force != "auto" else asked
        if level is None:
            return {
                **result,
                "reason": f"No feat/fix commits since {tag}, so there is nothing to release.",
                "notes": "",
            }
        version, first = bump(tag[1:], level), False
    return {
        **result,
        "release": True,
        "level": level,
        "version": version,
        "tag": f"v{version}",
        "notes": release_notes(commits, version, first),
        "reason": "first release, no tag yet" if first else f"{level} release after {tag}",
    }


def write_outputs(result: dict) -> None:
    out = os.environ.get("GITHUB_OUTPUT")
    if out:
        with open(out, "a") as f:
            for key in ("release", "version", "tag", "level", "sha", "reason"):
                f.write(f"{key}={str(result.get(key, '')).lower() if key == 'release' else result.get(key, '')}\n")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as f:
            if result["release"]:
                f.write(f"### Next version: {result['tag']}\n\n{result['reason']}.\n\n{result['notes']}\n")
            else:
                f.write(f"### Nothing to release\n\n{result['reason']}\n")


def replace_once(path: Path, pattern: str, replacement: str, flags: int = re.MULTILINE) -> None:
    text = path.read_text()
    new, count = re.subn(pattern, replacement, text, count=1, flags=flags)
    if count != 1:
        raise SystemExit(f"{path}: no match for {pattern!r}")
    path.write_text(new)


def set_version(version: str, root: Path = Path(".")) -> None:
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise SystemExit(f"Not a version: {version}")
    replace_once(root / "package.json", r'^(\s*"version": ")[^"]+(")', rf"\g<1>{version}\g<2>")
    replace_once(root / "src-tauri/tauri.conf.json", r'^(\s*"version": ")[^"]+(")', rf"\g<1>{version}\g<2>")
    for toml in ("src-tauri/Cargo.toml", "core/Cargo.toml"):
        replace_once(root / toml, r'^(version = ")[^"]+(")', rf"\g<1>{version}\g<2>")
    lock = root / "Cargo.lock"
    text = lock.read_text()
    text, count = re.subn(r'(name = "podsync(?:-core)?"\nversion = ")[^"]+(")', rf"\g<1>{version}\g<2>", text)
    if count != 2:
        raise SystemExit(f"Cargo.lock: expected podsync and podsync-core, found {count}")
    lock.write_text(text)
    pkgbuild = root / "packaging/arch/PKGBUILD"
    replace_once(pkgbuild, r"^pkgver=.*$", f"pkgver={version}")
    replace_once(pkgbuild, r"^pkgrel=.*$", "pkgrel=1")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("plan")
    p.add_argument("--force", choices=["auto", *LEVELS], default="auto")
    p.add_argument("--notes", type=Path, help="write the release notes here")
    s = sub.add_parser("set-version")
    s.add_argument("version")
    args = parser.parse_args(argv)
    if args.command == "plan":
        result = plan(args.force)
        write_outputs(result)
        if args.notes and result["release"]:
            args.notes.write_text(result["notes"])
        print(json.dumps({k: v for k, v in result.items() if k != "notes"}, indent=2))
        if result["release"]:
            print("\n" + result["notes"])
    else:
        set_version(args.version)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
