"""Tests of tools/doc_fragments.py and the committed fragments."""
import tempfile
import unittest
from pathlib import Path

import doc_fragments as d


class Helpers(unittest.TestCase):
    def test_branch_names_become_file_stems(self):
        self.assertEqual(d.branch_slug("wp/SIM-04-weapons"), "SIM-04-weapons")
        self.assertEqual(d.branch_slug("fix/1156-minimap-footprints"), "fix-1156-minimap-footprints")

    def test_table_cells_ignore_escaped_pipes(self):
        self.assertEqual(d.cells("| a | b \\| c | d |"), 3)
        lines = ["| a | b |", "|---|---|", "| 1 | 2 | 3 |"]
        self.assertEqual(len(d.check_tables(Path("x.md"), lines)), 1)

    def test_items_keep_their_continuation_lines(self):
        lines = ["- [ ] one", "  more of one", "- [?] two", "", "text", "- [x] three"]
        self.assertEqual([(m, b) for m, _, b in d.items(lines)],
                         [(" ", ["- [ ] one", "  more of one"]), ("?", ["- [?] two"]), ("x", ["- [x] three"])])


class Checks(unittest.TestCase):
    def test_a_behaviour_fragment_needs_its_pr_number_and_table(self):
        with tempfile.TemporaryDirectory() as t:
            p = Path(t) / "wp-x.md"
            p.write_text("# PR #?: something\n\nno table\n")
            self.assertEqual(len(d.check_behaviour(p)), 2)
            p.write_text("# PR #12: something\n\n" + d.TABLE_HEAD + "\n|---|---|---|---|---|\n| a | b | c | d | e |\n")
            self.assertEqual(d.check_behaviour(p), [])

    def test_a_todo_fragment_needs_a_title_and_known_marks(self):
        with tempfile.TemporaryDirectory() as t:
            p = Path(t) / "x.md"
            p.write_text("- [!] odd\n")
            self.assertEqual(len(d.check_todo(p)), 2)

    def test_the_committed_fragments_pass_the_check(self):
        self.assertEqual(d.check(), [])


if __name__ == "__main__":
    unittest.main()
