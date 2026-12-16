import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import release_tools as rt

ROOT = Path(__file__).resolve().parent.parent


def commit(repo: Path, message: str) -> None:
    subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "--allow-empty", "-qm", message],
        cwd=repo,
        check=True,
    )


class Parsing(unittest.TestCase):
    def test_types(self):
        self.assertEqual(rt.parse_commit("fix: a")["type"], "fix")
        self.assertEqual(rt.parse_commit("feat(ui): b")["scope"], "ui")
        self.assertIsNone(rt.parse_commit("Update stuff")["type"])
        self.assertIsNone(rt.parse_commit("feat:no space")["type"])

    def test_breaking(self):
        self.assertTrue(rt.parse_commit("feat!: x")["breaking"])
        self.assertTrue(rt.parse_commit("fix(core)!: x")["breaking"])
        self.assertTrue(rt.parse_commit("chore: x", "text\n\nBREAKING CHANGE: gone")["breaking"])
        self.assertFalse(rt.parse_commit("feat: x", "mentions BREAKING CHANGE in prose")["breaking"])

    def test_levels(self):
        c = rt.parse_commit
        self.assertIsNone(rt.bump_level([c("docs: x"), c("chore: y"), c("ci: z"), c("refactor: r")]))
        self.assertEqual(rt.bump_level([c("fix: x"), c("docs: y")]), "patch")
        self.assertEqual(rt.bump_level([c("fix: x"), c("feat: y")]), "minor")
        self.assertEqual(rt.bump_level([c("fix: x"), c("feat!: y"), c("feat: z")]), "major")
        self.assertEqual(rt.bump_level([c("docs: x", "BREAKING CHANGE: y")]), "major")

    def test_bump(self):
        self.assertEqual(rt.bump("0.1.9", "patch"), "0.1.10")
        self.assertEqual(rt.bump("0.1.9", "minor"), "0.2.0")
        self.assertEqual(rt.bump("1.4.2", "major"), "2.0.0")

    def test_notes_are_grouped(self):
        c = rt.parse_commit
        notes = rt.release_notes([c("fix: a"), c("feat(sync): b"), c("feat!: c"), c("docs: d")], "1.0.0")
        self.assertLess(notes.index("Breaking changes"), notes.index("Features"))
        self.assertLess(notes.index("Features"), notes.index("Bug fixes"))
        self.assertIn("- **sync:** b", notes)
        self.assertNotIn("docs", notes)


class Planning(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.repo = Path(self.dir.name)
        subprocess.run(["git", "init", "-q", "-b", "main"], cwd=self.repo, check=True)

    def tearDown(self):
        self.dir.cleanup()

    def tag(self, name: str):
        subprocess.run(["git", "tag", name], cwd=self.repo, check=True)

    def test_no_tag_starts_at_first_version_whatever_the_commits(self):
        commit(self.repo, "Initial import")
        r = rt.plan(cwd=self.repo)
        self.assertTrue(r["release"])
        self.assertEqual(r["version"], "0.1.0")

    def test_nothing_to_release(self):
        commit(self.repo, "feat: first")
        self.tag("v0.1.0")
        self.assertFalse(rt.plan(cwd=self.repo)["release"])  # no commits at all
        commit(self.repo, "docs: readme")
        commit(self.repo, "chore(release): v0.1.0 [skip ci]")
        r = rt.plan(cwd=self.repo)
        self.assertFalse(r["release"])
        self.assertIn("nothing to release", r["reason"])

    def test_versions_follow_the_commits_since_the_last_tag(self):
        commit(self.repo, "feat: first")
        self.tag("v0.1.0")
        commit(self.repo, "fix: a")
        self.assertEqual(rt.plan(cwd=self.repo)["version"], "0.1.1")
        commit(self.repo, "feat: b")
        self.assertEqual(rt.plan(cwd=self.repo)["version"], "0.2.0")
        commit(self.repo, "feat!: c")
        self.assertEqual(rt.plan(cwd=self.repo)["version"], "1.0.0")

    def test_only_the_newest_tag_counts(self):
        commit(self.repo, "feat: a")
        self.tag("v0.1.0")
        commit(self.repo, "feat: b")
        self.tag("v0.2.0")
        commit(self.repo, "fix: c")
        r = rt.plan(cwd=self.repo)
        self.assertEqual((r["last_tag"], r["version"], r["commits"]), ("v0.2.0", "0.2.1", 1))

    def test_force_applies_only_when_there_are_commits(self):
        commit(self.repo, "feat: a")
        self.tag("v0.1.0")
        self.assertFalse(rt.plan("major", cwd=self.repo)["release"])
        commit(self.repo, "docs: x")
        self.assertEqual(rt.plan("major", cwd=self.repo)["version"], "1.0.0")
        self.assertEqual(rt.plan("auto", cwd=self.repo)["release"], False)


class SettingVersions(unittest.TestCase):
    def test_every_file_is_updated(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in (
                "package.json",
                "src-tauri/tauri.conf.json",
                "src-tauri/Cargo.toml",
                "core/Cargo.toml",
                "Cargo.lock",
                "packaging/arch/PKGBUILD",
            ):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy(ROOT / name, root / name)
            (root / "packaging/arch/PKGBUILD").write_text(
                (root / "packaging/arch/PKGBUILD").read_text().replace("pkgrel=1", "pkgrel=3")
            )
            rt.set_version("1.2.3", root)
            self.assertIn('"version": "1.2.3"', (root / "package.json").read_text())
            self.assertIn('"version": "1.2.3"', (root / "src-tauri/tauri.conf.json").read_text())
            for toml in ("src-tauri/Cargo.toml", "core/Cargo.toml"):
                self.assertIn('version = "1.2.3"', (root / toml).read_text())
            lock = (root / "Cargo.lock").read_text()
            self.assertIn('name = "podsync"\nversion = "1.2.3"', lock)
            self.assertIn('name = "podsync-core"\nversion = "1.2.3"', lock)
            pkg = (root / "packaging/arch/PKGBUILD").read_text()
            self.assertIn("pkgver=1.2.3\n", pkg)
            self.assertIn("pkgrel=1\n", pkg)
            with self.assertRaises(SystemExit):
                rt.set_version("1.2", root)


if __name__ == "__main__":
    unittest.main()
