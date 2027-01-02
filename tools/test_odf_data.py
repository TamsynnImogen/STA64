"""Tests of tools/odf_data.py (the per-key ODF data) and the committed data itself."""
import csv
import tempfile
import unittest
from pathlib import Path

import odf_data as o


def write(path: Path, text: str):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class Names(unittest.TestCase):
    def test_reserved_device_names_and_trailing_dots(self):
        for key in ["con", "prn", "aux.log", "nul", "com#", "lpt#", "com1", "lpt9", "item."]:
            with self.subTest(key=key), self.assertRaises(o.DataError):
                o.file_name(key)
        for part in ["COM8", "Aux.ini", "nul", ".."]:
            with self.assertRaises(o.DataError):
                o.cfg_path(part, "good")
            with self.assertRaises(o.DataError):
                o.cfg_path("good", part)
        self.assertEqual(o.file_name("control#"), "control@.toml")

    def test_check_line_endings_reads_raw_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            keys, entries = Path(tmp) / "keys", Path(tmp) / "cfg"
            keys.mkdir()
            (entries / "sample").mkdir(parents=True)
            for path in [keys / "a.toml", entries / "sample" / "b.toml"]:
                path.write_bytes(b"# sample\r\n")
            (keys / "good.toml").write_bytes(b"# sample\n")
            self.assertEqual(len(list(o.check_line_endings(keys, entries))), 2)

    def test_digit_runs_collapse_and_file_names_are_portable(self):
        self.assertEqual(o.norm_key("weapon12Name"), "weapon#name")
        self.assertEqual(o.norm_key("STA64_fireArc2"), "sta64_firearc2")
        self.assertEqual(o.file_name("weapon#name"), "weapon@name.toml")
        self.assertEqual(o.file_name("<prefix>tooltip"), "{prefix}tooltip.toml")
        with self.assertRaises(o.DataError):
            o.file_name("bad/key")


class Rules(unittest.TestCase):
    def load(self, name, text):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp) / "aip"
            folder.mkdir()
            (folder / name).write_text(text, encoding="utf-8")
            return o.load_rules("aip", Path(tmp))

    def test_reads_a_statement_graded_per_game(self):
        (rule,) = self.load("the_list.some_field.toml",
                            'file = ".aip"\nentry = "the_list.Some_Field"\nnote = "n"\nignored = ["A1"]\n'
                            'status = { A2 = "yes", FO3 = "yes", FO4 = "partial", Roots = "yes" }\n')
        self.assertEqual((rule["entry"], rule["status"], rule["games"]["FO4"]), ("the_list.Some_Field", "partial", "partial"))
        self.assertNotIn("A1", rule["games"])

    def test_refuses_what_a_record_must_not_be(self):
        good = 'file = ".aip"\nentry = "key"\nnote = "n"\nstatus = "yes"\n'
        self.assertEqual(len(self.load("key.toml", good)), 1)
        for name, text, message in (
            ("other.toml", good, "belongs in"),
            ("key.toml", good.replace(".aip", ".tt"), "`file` must be"),
            ("key.toml", good.replace('note = "n"\n', ""), "no `note`"),
            ("key.toml", good.replace("yes", "maybe"), "bad status"),
            ("key.toml", good + "count = 3\n", "unknown field"),
            ("key.txt", good, "belongs in"),
        ):
            with self.subTest(message=message), self.assertRaisesRegex(o.DataError, message):
                self.load(name, text)


class RoundTrip(unittest.TestCase):
    def test_import_then_load_keeps_every_cell(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            sup, man, cfg = d / "s.csv", d / "m.csv", d / "c.csv"
            with open(sup, "w", newline="") as fh:
                w = csv.writer(fh)
                w.writerow(["key", "status", "note", "ignored", "verified"])
                w.writerow(["weapon#name", "partial", 'a "quoted", comma\\note', "FO4;A1", "A2:exe;A1:bench"])
                w.writerow(["onlysupport", "no", "", "", ""])
            with open(man, "w", newline="") as fh:
                w = csv.writer(fh)
                w.writerow(["key", "engine", "kind", "purpose"])
                w.writerow(["weapon1Name", "A2;FO4?", "string", "Ünïcode purpose"])
            with open(cfg, "w", newline="") as fh:
                w = csv.writer(fh)
                w.writerow(["file", "entry", "status", "note", "ignored", "verified"])
                w.writerow(["RTS_CFG.h", "SOME_ENTRY", "yes", "x", "A1", "A2:exe"])
            o.import_csv(sup, man, cfg, odf_dir=d / "odf", cfg_dir=d / "cfg")
            keys = o.load_keys(d / "odf")
            k = keys["weapon#name"]
            self.assertEqual(k["key"], "weapon1Name")
            self.assertEqual(k["manual"], dict(engine="A2;FO4?", kind="string", purpose="Ünïcode purpose"))
            self.assertEqual(k["support"], dict(status="partial", note='a "quoted", comma\\note',
                                                games={"A2": "partial", "FO3": "partial", "Roots": "partial"},
                                                ignored=["A1", "FO4"], verified={"A1": "bench", "A2": "exe"}))
            self.assertIsNone(keys["onlysupport"]["manual"])
            [c] = o.load_cfg(d / "cfg")
            self.assertEqual((c["file"], c["entry"], c["ignored"], c["verified"]),
                             ("RTS_CFG.h", "SOME_ENTRY", ["A1"], {"A2": "exe"}))
            self.assertTrue((d / "cfg" / "rts_cfg.h" / "some_entry.toml").exists())

    def test_a_base_limits_the_import_to_the_rows_a_branch_changed(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            write(d / "odf" / "a.toml", 'key = "a"\n\n[support]\nstatus = "yes"\nnote = "changed on main"\n')
            write(d / "base.csv", "key,status,note,ignored,verified\na,no,,,\nb,no,,,\n")
            write(d / "branch.csv", "key,status,note,ignored,verified\na,no,,,\nb,partial,branch,,\n")
            o.import_csv(support=d / "branch.csv", odf_dir=d / "odf", cfg_dir=d / "cfg",
                         bases={"support": d / "base.csv"})
            keys = o.load_keys(d / "odf")
            self.assertEqual(keys["a"]["support"]["note"], "changed on main")
            self.assertEqual(keys["b"]["support"]["status"], "partial")

    def test_bad_cells_are_refused(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            write(d / "odf" / "k.toml", 'key = "k"\n[support]\nstatus = "maybe"\n')
            with self.assertRaises(o.DataError):
                o.load_keys(d / "odf")
            write(d / "odf" / "k.toml", 'key = "k"\n[support]\nstatus = "yes"\nignored = ["FO"]\n')
            with self.assertRaises(o.DataError):
                o.load_keys(d / "odf")
            write(d / "odf" / "k.toml", 'key = "K2"\n[manual]\nkind = "int"\n')
            with self.assertRaisesRegex(o.DataError, "belongs in k@.toml"):
                o.load_keys(d / "odf")


class PerGameStatus(unittest.TestCase):
    def load(self, support: str):
        with tempfile.TemporaryDirectory() as d:
            write(Path(d) / "k.toml", 'key = "k"\n[support]\n' + support)
            return o.load_keys(Path(d))["k"]["support"]

    def test_a_word_stands_for_every_game_not_ignored(self):
        sup = self.load('status = "yes"\nignored = ["A1"]\n')
        self.assertEqual(sup["status"], "yes")
        self.assertEqual(sup["games"], {"A2": "yes", "FO3": "yes", "FO4": "yes", "Roots": "yes"})

    def test_a_table_gives_one_word_per_game_and_an_overall_word(self):
        for table, overall in [('A1 = "no", A2 = "yes", FO3 = "yes", FO4 = "yes", Roots = "yes"', "partial"),
                               ('A1 = "parsed", A2 = "no", FO3 = "no", FO4 = "no", Roots = "no"', "parsed"),
                               ('A1 = "partial", A2 = "partial", FO3 = "partial", FO4 = "partial", Roots = "partial"',
                                "partial")]:
            with self.subTest(table=table):
                self.assertEqual(self.load(f"status = {{ {table} }}\n")["status"], overall)
        sup = self.load('status = { A2 = "no", FO3 = "yes", FO4 = "yes", Roots = "yes" }\nignored = ["A1"]\n')
        self.assertEqual(sup["status"], "partial")
        self.assertEqual(o.games_text(sup), "A2:no;FO3:yes;FO4:yes;Roots:yes")
        self.assertEqual(o.status_cell(sup["status"], o.games_text(sup)), "partial (A2 no; FO3, FO4, Roots yes)")
        self.assertEqual(o.support_lines(sup)[0],
                         'status = { A2 = "no", FO3 = "yes", FO4 = "yes", Roots = "yes" }')

    def test_bad_tables_are_refused(self):
        for support, msg in [('status = { A1 = "yes" }\n', "lacks A2"),
                             ('status = { A1 = "no", A2 = "yes", FO3 = "yes", FO4 = "yes", Roots = "yes" }\n'
                              'ignored = ["A1"]\n', "A1, which is in `ignored`"),
                             ('status = { FO = "yes" }\n', "bad status entry"),
                             ('status = { A1 = "maybe" }\n', "bad status entry"),
                             ('status = ["yes"]\n', "must be a word"),
                             ('status = {}\n', "status table is empty"),
                             ('status = {}\nignored = ["A1", "A2", "FO3", "FO4", "Roots"]\n', "must be one word"),
                             ('status = { A1 = "yes" }\nignored = ["A1", "A2", "FO3", "FO4", "Roots"]\n',
                              "must be one word")]:
            with self.subTest(support=support), self.assertRaisesRegex(o.DataError, msg):
                self.load(support)


    def test_one_game_parsed_and_the_rest_no_is_parsed(self):
        self.assertEqual(o.overall_status({"A1": "parsed", "A2": "no"}), "parsed")
        with self.assertRaises(o.DataError):
            o.overall_status({})

    def test_a_config_entry_takes_a_table_too(self):
        with tempfile.TemporaryDirectory() as d:
            write(Path(d) / "rts_cfg.h" / "some_entry.toml",
                  'file = "RTS_CFG.h"\nentry = "SOME_ENTRY"\n'
                  'status = { A2 = "yes", FO3 = "no", FO4 = "no", Roots = "no" }\nignored = ["A1"]\n')
            [c] = o.load_cfg(Path(d))
            self.assertEqual(c["status"], "partial")
            self.assertEqual(c["games"], {"A2": "yes", "FO3": "no", "FO4": "no", "Roots": "no"})
            self.assertIn('status = { A2 = "yes", FO3 = "no", FO4 = "no", Roots = "no" }', o.cfg_text(c))

    def test_the_key_table_and_the_counts_carry_the_per_game_words(self):
        import odf_progress
        with tempfile.TemporaryDirectory() as d:
            write(Path(d) / "mixed.toml", 'key = "mixed"\n[support]\n'
                  'status = { A2 = "no", FO3 = "yes", FO4 = "yes", Roots = "partial" }\nignored = ["A1"]\n')
            write(Path(d) / "plain.toml", 'key = "plain"\n[support]\nstatus = "yes"\n')
            keys = o.load_keys(Path(d))
        scan = {"mixed": dict(key="mixed", A1="1", A2="1", FO="1", kind="int"),
                "plain": dict(key="plain", A1="1", A2="1", FO="0", kind="int"),
                "none": dict(key="none", A1="0", A2="1", FO="0", kind="int")}
        rows = {r[0]: r for r in o.key_rows(keys, scan)}
        self.assertEqual(o.KEY_COLUMNS[10], "sta64_games")
        self.assertEqual(rows["mixed"][7], "partial")
        self.assertEqual(rows["mixed"][10], "A2:no;FO3:yes;FO4:yes;Roots:partial")
        self.assertEqual(rows["plain"][10], "")
        counts = odf_progress.per_game(keys, list(rows.values()))
        self.assertEqual(counts["A1"], dict(yes=1, partial=0, parsed=0, no=0, ignored=1))
        self.assertEqual(counts["A2"], dict(yes=1, partial=0, parsed=0, no=2, ignored=0))
        self.assertEqual(counts["Roots"], dict(yes=0, partial=1, parsed=0, no=0, ignored=0))
        self.assertEqual(counts["FO3"], dict(yes=1, partial=0, parsed=0, no=0, ignored=0))


class Join(unittest.TestCase):
    def test_manual_tags_scan_and_ignored_make_the_game_columns(self):
        keys = {
            "a": dict(key="aKey", manual=dict(engine="A2;FO4", kind="", purpose="p"), support=None),
            "b": dict(key="b", manual=None,
                      support=dict(status="yes", note="n", ignored=["A1", "FO3", "FO4", "Roots"], verified={})),
        }
        scan = {"a": dict(key="akey", A1="1", A2="0", FO="0", kind="int"),
                "b": dict(key="bKey", A1="1", A2="1", FO="1", kind="bool")}
        rows = {r[0]: r for r in o.key_rows(keys, scan)}
        self.assertEqual(rows["aKey"], ["aKey", "1", "1", "4", "0", "int", "p", "no", "", "", ""])
        self.assertEqual(rows["bKey"], ["bKey", "x", "1", "x", "0", "bool", "", "yes", "n", "A1;FO3;FO4;Roots", ""])

    def test_only_confirmed_present_keys_get_the_ignored_marker(self):
        support = dict(status="yes", note="", ignored=["A1", "A2", "FO3", "FO4", "Roots"], verified={})
        for engine, expected in [("A2?", ["0", "?", "0"]),
                                 ("A2;FO4?", ["0", "x", "4"]),
                                 ("FO4", ["0", "0", "x"])]:
            with self.subTest(engine=engine):
                keys = {"sample": dict(key="sample", manual=dict(engine=engine, kind="", purpose=""), support=support)}
                [row] = o.key_rows(keys, {})
                self.assertEqual(row[1:4], expected)
                self.assertEqual(row[9], "A1;A2;FO3;FO4;Roots")
                if row[3] == "0":
                    self.assertNotIn("x: A1;A2;FO3;FO4;Roots", o.keys_md([row])[-1])

        scan = {"sample": dict(key="sample", A1="0", A2="0", FO="4", kind="bool")}
        [row] = o.key_rows({"sample": dict(key="sample", manual=None, support=support)}, scan)
        self.assertEqual(row[1:4], ["0", "0", "x"])


class TemplateSpellings(unittest.TestCase):
    def test_race_icon_spellings_join_their_template(self):
        keys = {"<factionname>raceicon": dict(key="<factionname>RaceIcon", manual=None,
                                              support=dict(status="partial", note="", ignored=[], verified={})),
                "<factionname>raceiconh": dict(key="<factionname>RaceIconH", manual=None, support=None)}
        scan = {"xraceicon": dict(key="xRaceIcon", A1="0", A2="1", FO="0", kind="string"),
                "yraceicon": dict(key="yRaceIcon", A1="0", A2="0", FO="1", kind="string"),
                "xraceiconh": dict(key="xRaceIconH", A1="0", A2="1", FO="0", kind="string"),
                "otherkey": dict(key="otherKey", A1="1", A2="0", FO="0", kind="int")}
        rows = {r[0]: r for r in o.key_rows(keys, scan)}
        self.assertEqual(sorted(rows), ["<factionname>RaceIcon", "<factionname>RaceIconH", "otherKey"])
        self.assertEqual(rows["<factionname>RaceIcon"][1:4], ["0", "1", "1"])
        self.assertEqual(rows["<factionname>RaceIconH"][1:4], ["0", "1", "0"])
        self.assertEqual(rows["<factionname>RaceIcon"][7], "partial")

    def test_a_spelling_with_its_own_file_or_no_template_keeps_its_row(self):
        keys = {"xraceicon": dict(key="xRaceIcon", manual=None, support=None)}
        scan = {"xraceicon": dict(key="xRaceIcon", A1="1", A2="0", FO="0", kind="string"),
                "yraceicon": dict(key="yRaceIcon", A1="1", A2="0", FO="0", kind="string")}
        self.assertEqual(sorted(r[0] for r in o.key_rows(keys, scan)), ["xRaceIcon", "yRaceIcon"])


class CommittedData(unittest.TestCase):
    def test_the_committed_data_passes_the_check(self):
        self.assertEqual(o.check(), [])


if __name__ == "__main__":
    unittest.main()
