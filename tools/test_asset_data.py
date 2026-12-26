"""Tests of tools/asset_data.py and the committed asset format records."""
import csv
import tempfile
import unittest
from pathlib import Path

import asset_data as a

GOOD = 'feature = "sod.node.example"\nwhat = "An example"\ncode = ["tools/asset_data.py"]\n\n[support]\n' \
       'status = { A2 = "yes", FO3 = "yes", FO4 = "partial", Roots = "yes" }\nnote = "A | limit"\n' \
       'ignored = ["A1"]\nverified = { A2 = "bench" }\n'


class Records(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name) / "assets"

    def put(self, text=GOOD, path="sod/node.example.toml"):
        p = self.dir / path
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(text.encode())

    def refused(self, message):
        with self.assertRaisesRegex(a.DataError, message):
            a.load(self.dir)

    def test_a_good_file_loads(self):
        self.put()
        [e] = a.load(self.dir)
        self.assertEqual((e["feature"], e["family"], e["support"]["status"]), ("sod.node.example", "sod", "partial"))
        self.assertEqual(e["support"]["games"]["FO4"], "partial")
        self.assertNotIn("A1", e["support"]["games"])

    def test_the_file_name_follows_the_feature(self):
        self.put(path="sod/node.other.toml")
        self.refused("belongs in .*node.example.toml")

    def test_a_feature_in_another_familys_folder_is_refused(self):
        self.put(path="sprite/node.example.toml")
        self.refused("belongs in")

    def test_unknown_family_field_game_and_word_are_refused(self):
        for old, new, message in (("sod.node", "mesh.node", "unknown family 'mesh'"),
                                  ('what = "An example"', 'what = "x"\nweight = 3', "unknown field.* weight"),
                                  ('note = "A | limit"', 'nota = "x"', "unknown field.* nota"),
                                  ('["A1"]', '["A3"]', "bad ignored profile 'A3'"),
                                  ('FO4 = "partial"', 'FO4 = "nearly"', "bad status entry FO4"),
                                  ('"bench"', '"seen"', "bad verified entry A2"),
                                  ("sod.node.example", "sod.Node.example", "lower case")):
            with self.subTest(new):
                self.assertIn(old, GOOD)
                self.put(GOOD.replace(old, new))
                self.refused(message)

    def test_missing_parts_are_refused(self):
        for text, message in ((GOOD.replace('what = "An example"\n', ""), "no `what`"),
                              (GOOD.split("[support]")[0], r"no \[support\]"),
                              (GOOD.replace(', Roots = "yes"', ""), "lacks Roots")):
            with self.subTest(message):
                self.put(text)
                self.refused(message)

    def test_crlf_and_stray_files_are_refused(self):
        self.put(GOOD.replace("\n", "\r\n"))
        self.refused("LF line endings")
        self.put()
        self.put("x", "sod/notes.md")
        self.refused("only <family>/<name>.toml")
        (self.dir / "sod/notes.md").unlink()
        self.put(path="node.example.toml")
        self.refused("only <family>/<name>.toml")

    def test_an_empty_folder_is_refused(self):
        self.dir.mkdir()
        self.refused("no feature files")

    def test_every_problem_is_listed(self):
        self.put(path="sod/one.toml")
        self.put(path="sod/two.toml")
        self.refused(r"(?s)one\.toml.*\n.*two\.toml")

    def test_moved_code_is_only_a_hint(self):
        self.put(GOOD.replace("tools/asset_data.py", "crates/gone.rs"))
        entries = a.load(self.dir)
        self.assertEqual(a.moved_code(entries), ["sod.node.example: crates/gone.rs does not exist"])

    def test_render_writes_the_table_and_the_counts(self):
        self.put()
        out = self.dir.parent / "out"
        self.assertEqual(a.render(out, a.load(self.dir)), 1)
        with open(out / "asset_features.csv", newline="", encoding="utf-8") as fh:
            [row] = csv.DictReader(fh)
        self.assertEqual(row["sta64_games"], "A2:yes;FO3:yes;FO4:partial;Roots:yes")
        self.assertEqual((row["ignored"], row["verified"], row["sta64_note"]), ("A1", "A2:bench", "A | limit"))
        md = (out / "asset_features.md").read_text(encoding="utf-8")
        self.assertIn("| yes | 0 | 1 | 1 | 0 | 1 |", md)
        self.assertIn("| ignored | 1 | 0 | 0 | 0 | 0 |", md)
        self.assertIn("partial (A2, FO3, Roots yes; FO4 partial)", md)
        self.assertIn("A \\| limit", md)


class CommittedData(unittest.TestCase):
    def test_the_committed_records_load(self):
        self.assertEqual({e["family"] for e in a.load()}, set(a.FAMILIES))


if __name__ == "__main__":
    unittest.main()
