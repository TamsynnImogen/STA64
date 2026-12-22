"""Tests of tools/changesets.py and the committed changesets."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import changesets as c

LOG = "# Changelog\n\nIntro.\n\n## 1.0.1-alpha (2026-01-01)\n\n- Old.\n"


class Committed(unittest.TestCase):
    def test_the_committed_changesets_and_changelog_are_valid(self):
        self.assertEqual(c.check(), [])
        keys = [c.semver_key(v) for v, _, _ in c.sections(c.CHANGELOG.read_text(encoding="utf-8"))]
        self.assertEqual(keys, sorted(keys, reverse=True))


class Changesets(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir, self.log = Path(tmp.name) / "sets", Path(tmp.name) / "CHANGELOG.md"
        self.dir.mkdir()
        (self.dir / "README.md").write_text("not a changeset\n")
        self.log.write_text(LOG)
        for name, value in (("CHANGESETS", self.dir), ("CHANGELOG", self.log),
                            ("pull_request", lambda p: " (#7)")):
            p = patch.object(c, name, value)
            p.start()
            self.addCleanup(p.stop)

    def test_add_writes_the_pnpm_format_and_never_overwrites(self):
        p = c.add("fix-x", "patch", "Fixed.")
        self.assertEqual(p.read_text(), '---\n"sta64": patch\n---\n\nFixed.\n')
        self.assertEqual(c.add("fix-x", None, "").name, "fix-x-2.md")
        self.assertEqual(c.check(), [])

    def test_add_leaves_no_file_behind_when_the_text_is_missing(self):
        with self.assertRaises(c.Error):
            c.add("fix-x", "patch", " ")
        self.assertEqual(c.paths(), [])

    def test_check_rejects_malformed_files(self):
        bad = [b"Text\n", b"---\nText\n", b'---\n"sta64": huge\n---\n\nText\n', b'---\n"other": patch\n---\n\nText\n',
               b'---\n"sta64": patch\n---\n', b"---\n---\n\nText\n", b'---\r\n"sta64": patch\r\n---\r\n\r\nText\r\n',
               b'---\n"sta64": patch\n---\n\n## Heading\n']
        for n, raw in enumerate(bad):
            (self.dir / f"bad-{n}.md").write_bytes(raw)
        self.assertEqual(len(c.check()), len(bad))

    def test_a_release_groups_the_changes_and_consumes_every_changeset(self):
        c.add("a", "patch", "Fixed.\n\nMore.")
        c.add("b", "minor", "Added.")
        c.add("c", None, "")
        self.assertEqual(c.release("1.1.0-alpha.1", "2026-02-02"), 2)
        self.assertEqual(self.log.read_text(), LOG.replace(
            "## 1.0.1", "## 1.1.0-alpha.1 (2026-02-02)\n\n### Minor changes\n\n- Added. (#7)\n\n"
            "### Patch changes\n\n- Fixed. (#7)\n\n  More.\n\n## 1.0.1"))
        self.assertEqual(c.paths(), [])
        self.assertTrue((self.dir / "README.md").exists())
        self.assertTrue(c.notes("1.1.0-alpha.1").startswith("### Minor changes\n\n- Added."))
        self.assertEqual(c.notes("1.0.1-alpha"), "- Old.\n")

    def test_a_text_that_names_its_pull_requests_gets_no_other_number(self):
        c.add("a", "patch", "Fixed (#3, #4).")
        c.release("1.1.0", "2026-02-02")
        self.assertIn("- Fixed (#3, #4).\n", self.log.read_text())

    def test_a_refused_release_changes_nothing(self):
        p = c.add("a", "patch", "Fixed.")
        for version in ("1.0.1-alpha", "1.0.0", "v1.1.0", "1.1"):
            with self.assertRaises(c.Error):
                c.release(version, "2026-02-02")
        self.assertTrue(p.exists())
        self.assertEqual(self.log.read_text(), LOG)

    def test_notes_need_the_section_and_no_changeset_left_over(self):
        with self.assertRaises(c.Error):
            c.notes("9.9.9")
        c.add("a", "patch", "Fixed.")
        with self.assertRaises(c.Error):
            c.notes("1.0.1-alpha")

    def test_versions_order_as_semver(self):
        order = ["1.0.1-alpha", "1.1.0-alpha.2", "1.1.0-alpha.10", "1.1.0-beta.1", "1.1.0", "1.10.0"]
        self.assertEqual(sorted(reversed(order), key=c.semver_key), order)


if __name__ == "__main__":
    unittest.main()
