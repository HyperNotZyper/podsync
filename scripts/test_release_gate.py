import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release_gate as g  # noqa: E402

LOG = "# Changelog\n\n## [Unreleased]\n\n## [1.0.0] - 2026-01-01\n\n- First.\n\n## [0.9.0]\n\n- Old.\n"


class GateTests(unittest.TestCase):
    def test_ok_when_new_higher_and_documented(self):
        self.assertEqual(g.gate("1.0.0", ["v0.1.0", "v0.9.0"], LOG), [])
        self.assertEqual(g.gate("1.0.0", [], LOG), [])

    def test_existing_tag_fails(self):
        p = g.gate("1.0.0", ["v1.0.0"], LOG)
        self.assertTrue(any("already exists" in x for x in p), p)

    def test_not_higher_than_the_newest_tag_fails(self):
        p = g.gate("0.9.0", ["v1.0.0"], LOG)
        self.assertTrue(any("not higher" in x for x in p), p)
        self.assertEqual(g.newest_tag(["v0.9.0", "v0.10.0", "junk", "v0.2.0"]), (0, 10, 0))

    def test_missing_changelog_section_fails(self):
        p = g.gate("1.1.0", ["v1.0.0"], LOG)
        self.assertTrue(any("## [1.1.0]" in x for x in p), p)

    def test_notes_are_the_section_only(self):
        self.assertEqual(g.changelog_section(LOG, "1.0.0"), "- First.")
        self.assertIsNone(g.changelog_section(LOG, "2.0.0"))


if __name__ == "__main__":
    unittest.main()
