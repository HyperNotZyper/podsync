"""Tests for scripts/version.py, always on a temporary copy of the tree."""
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
sys.path.insert(0, str(HERE))
import version  # noqa: E402

FILES = [
    "VERSION",
    "package.json",
    "core/Cargo.toml",
    "src-tauri/Cargo.toml",
    "Cargo.lock",
    "src-tauri/tauri.conf.json",
    "packaging/arch/PKGBUILD",
    "README.md",
]


class VersionTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for rel in FILES:
            dest = self.root / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(REPO / rel, dest)

    def tearDown(self):
        self.tmp.cleanup()

    def test_the_repository_itself_is_consistent(self):
        self.assertEqual(version.check(REPO), [])

    def test_set_writes_every_place_and_resets_pkgrel(self):
        pk = self.root / "packaging/arch/PKGBUILD"
        pk.write_text(pk.read_text().replace("pkgrel=1", "pkgrel=3"))
        changed = version.set_version(self.root, "2.3.4")
        self.assertIn("VERSION", changed)
        self.assertEqual(version.check(self.root), [])
        self.assertEqual((self.root / "VERSION").read_text(), "2.3.4\n")
        self.assertIn("pkgver=2.3.4\npkgrel=1", pk.read_text())
        lock = (self.root / "Cargo.lock").read_text()
        self.assertIn('name = "podsync"\nversion = "2.3.4"', lock)
        self.assertIn('name = "podsync-core"\nversion = "2.3.4"', lock)
        self.assertIn("**v2.3.4**", (self.root / "README.md").read_text())
        # Dependencies in Cargo.lock keep their own versions.
        other = (REPO / "Cargo.lock").read_text().count("\nversion = ")
        self.assertEqual(lock.count("\nversion = "), other)

    def test_bump_patch_minor_major(self):
        version.set_version(self.root, "1.2.3")
        for kind, want in [("patch", "1.2.4"), ("minor", "1.3.0"), ("major", "2.0.0")]:
            version.set_version(self.root, "1.2.3")
            self.assertEqual(version.main(["--root", str(self.root), "bump", kind]), 0)
            self.assertEqual(version.read_version(self.root), want)
            self.assertEqual(version.check(self.root), [])

    def test_check_lists_every_place_that_differs(self):
        version.set_version(self.root, "1.0.0")
        p = self.root / "package.json"
        p.write_text(p.read_text().replace('"version": "1.0.0"', '"version": "0.9.0"', 1))
        t = self.root / "src-tauri/tauri.conf.json"
        t.write_text(t.read_text().replace('"version": "1.0.0"', '"version": "0.9.1"', 1))
        problems = version.check(self.root)
        self.assertEqual(len(problems), 2, problems)
        self.assertTrue(any(x.startswith("package.json: 0.9.0") for x in problems))
        self.assertTrue(any(x.startswith("src-tauri/tauri.conf.json: 0.9.1") for x in problems))
        self.assertEqual(version.main(["--root", str(self.root), "check"]), 1)

    def test_an_invalid_version_is_refused(self):
        for bad in ["v1.0.0", "1.0", "1.0.0-beta", "01.0.0", ""]:
            with self.assertRaises(version.VersionError, msg=bad):
                version.set_version(self.root, bad)
        (self.root / "VERSION").write_text("one\n")
        self.assertTrue(version.check(self.root)[0].startswith("VERSION:"))

    def test_a_missing_place_is_reported(self):
        (self.root / "packaging/arch/PKGBUILD").unlink()
        self.assertTrue(any("PKGBUILD" in p for p in version.check(self.root)))

    def test_cli_print(self):
        out = subprocess.run(
            [sys.executable, str(HERE / "version.py"), "--root", str(self.root), "print"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
        self.assertEqual(out.strip(), (self.root / "VERSION").read_text().strip())


if __name__ == "__main__":
    unittest.main()
