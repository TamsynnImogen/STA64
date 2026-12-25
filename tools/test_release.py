"""Tests of tools/release.py: what each step refuses, without git or GitHub."""
import io
import unittest
from argparse import Namespace
from contextlib import redirect_stdout
from unittest.mock import patch

import release as r

V = "1.2.0-alpha.1"
FILES = [n for p in r.PACKAGES for n in (f"sta64-{V}-{p}", f"sta64-{V}-{p}.sha256")]


def release(names, draft=True):
    return {"isDraft": draft, "url": "u", "body": "notes", "assets": [{"name": n} for n in names]}


class Steps(unittest.TestCase):
    def step(self, step, yes=True, dry_run=False, **state):
        """Run a step against a pretended state; returns the commands it ran."""
        calls = []

        def run(*args, cwd=None):
            calls.append(" ".join(map(str, args)))
            return ""
        state = {"remote_tag": "", "release_pr": None, "draft": None, "latest_run": None, **state}
        patches = [patch.object(r, k, lambda *_, v=v: v) for k, v in state.items()] + [patch.object(r, "run", run)]
        for p in patches:
            p.start()
            self.addCleanup(p.stop)
        self.out = io.StringIO()
        with redirect_stdout(self.out):
            step(Namespace(version=V, yes=yes, dry_run=dry_run))
        return calls

    def test_prepare_refuses_a_version_already_under_way(self):
        for state in ({"remote_tag": "abc"}, {"release_pr": {"url": "u", "state": "OPEN"}}):
            with self.assertRaises(r.Error):
                self.step(r.prepare, **state)

    def test_a_dry_run_of_prepare_pushes_nothing_and_removes_its_worktree(self):
        calls = self.step(r.prepare, dry_run=True)
        self.assertFalse([c for c in calls if "push" in c or "pr create" in c])
        self.assertTrue(calls[-1].startswith("git worktree remove"))

    def test_tag_needs_the_merged_pr_and_tags_its_merge_commit(self):
        for pr in (None, {"url": "u", "state": "OPEN", "mergeCommit": None}):
            with self.assertRaises(r.Error):
                self.step(r.tag, release_pr=pr)
        merged = {"url": "u", "state": "MERGED", "mergeCommit": {"oid": "abc"}}
        self.assertEqual(self.step(r.tag, release_pr=merged)[-1], f"git push origin abc:refs/tags/v{V}")

    def test_publish_refuses_a_missing_incomplete_or_published_release(self):
        for rel in (None, release(FILES[1:]), release(FILES, draft=False)):
            with self.assertRaises(r.Error):
                self.step(r.publish, draft=rel)

    def test_publish_drops_the_updater_files_and_marks_a_prerelease(self):
        calls = self.step(r.publish, draft=release(FILES + ["update-linux-x86_64.zip"]))
        self.assertEqual(calls, [f"gh release delete-asset v{V} update-linux-x86_64.zip --yes",
                                 f"gh release edit v{V} --draft=false --prerelease"])
        self.assertFalse(r.is_prerelease("1.2.0"))

    def test_without_a_terminal_or_yes_nothing_is_published(self):
        with patch.object(r.sys, "stdin", io.StringIO()), self.assertRaises(r.Error):
            self.step(r.publish, yes=False, draft=release(FILES))


if __name__ == "__main__":
    unittest.main()
