"""Synthetic-only regressions for data_inventory.py census."""

import contextlib
import io
import json
import os
import sqlite3
import struct
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from legacy_inventory import cli
from legacy_inventory.evidence import (
    APPLIED, IGNORED, MISSING, PARSED, UNKNOWN, record_status,
)
from legacy_inventory.extract import FORMATS, extract, family, subscripts
from legacy_inventory.reader import ROOT, NoInventory, discover, frames, stream

READER = Path(os.environ.get("STA64_LEGACY_READER", ROOT / "target/debug/examples/legacy_formats"))
SAMPLES = {
    "Data/RTS_CFG.H": b'#define COST 5\n#define CAP COST\n#include "other.h"\n',
    "Data/events.DaT": b'Launch{\n Sound "launch.wav"\n Table\n}\n',
    "Data/input.map": b'Order {\n+ keyboard Shift+X\n}\n',
    "Data/info.ini": b"[Mod]\nName=Example\nAssetVersion=20000\n[Modules]\nactive14=Demo\n",
    "Data/mshell.set": b'first.bzn\nnone\n-\n',
    "Data/ai/aips/plan.aip": b'int score = 2;\nBuild plan[CAP] =\n{\n"probe", 1, 0,\n};\n',
    "Data/formations/orbit.frm": (b'char formationName[8] = "Orbit";\nint m_formationID = 1;\n'
                                  b'float m_shipRadius = 1;\nFormationSpecElement formationSpec[1] =\n'
                                  b"{\n0, 0, 1, 2, 'S','F','D','C','B','X','?'\n};"),
    "Data/bzn/first.bzn": b"version [1] =\n2\nBinaryMode [1] =\nfalse\n",
    "Data/misc/gui_probe.cfg": b'#include "caller.cfg"\nWidth = 3\n',
    "Data/missions/testS.dsl": b"MZ" + bytes(58) + struct.pack("<I", 64) + b"PE\0\0"
                               + struct.pack("<HH12xHH", 0x14C, 1, 0, 0x2000) + bytes(40),
    "Data/rules/test.dsr": b"\0\x80new",
    "Data/missions/entry.lua": b'function Start() require("helper")\nTest:run() end\n',
    "Data/odf/ships/probe.odf": (b'classLabel = "craft"\n//*******\nWeapon2 = "beam"\n'
                                  b'//********/\nwEaPon17 = "beam"\n'),
    "Data/sprites/probe.spr": b"sprite_table\n@reference=64\nicon atlas 0 0 8 8\n",
    "Data/techtree/example.tt": b"probe.odf 1 depot.odf\n",
    "Data/techtree/example.xml": b'<techtree><object ODF="probe.odf"/></techtree>',
}


def features(path, payload):
    return {(role, name): lines for role, name, _, _, lines in extract(path, payload, {})["features"]}


class ExtractionTests(unittest.TestCase):
    def test_dialects(self):
        self.assertEqual(set(FORMATS), {p.lower().rsplit(".", 1)[1] for p in SAMPLES})
        for path, data in SAMPLES.items():
            with self.subTest(path=path):
                self.assertTrue(extract(path.removeprefix("Data/"), data, {})["features"])
        self.assertIn(("formation flag", "F"), features("test.frm", SAMPLES["Data/formations/orbit.frm"]))
        self.assertIn(("binding", "+keyboard"), features("input.map", SAMPLES["Data/input.map"]))
        self.assertIn(("key", "Modules/active14"), features("info.ini", SAMPLES["Data/info.ini"]))
        self.assertIn(("attribute", "techtree/object@ODF"), features("techtree/a.xml", SAMPLES["Data/techtree/example.xml"]))
        self.assertIn(("field", "Table"), features("events.odf", SAMPLES["Data/events.DaT"]))

    def test_identifiers_tracks_and_negative_modifiers(self):
        s = b'Activate {\n + keyboard A\n - keyboard Shift\n}\n'
        self.assertIn(("binding", "-keyboard"), features("input.map", s))
        s = b'@reference=64\n@tmaterial=additive\nicon atlas 1 2 3 4 @anim=cycle @cursor\n'
        rows = features("demo.spr", s)
        self.assertIn(("directive", "@reference"), rows)
        self.assertIn(("enum", "@tmaterial=additive"), rows)
        self.assertIn(("flag", "@cursor"), rows)
        s = b'// "skip"\n"ACTIVATE", "two lines\ncontinued"\n"SECOND", "text"'
        strings = extract("dynamic_localized_strings.h", s, {})
        self.assertIn(["defines string", "SECOND", [4]], strings["refs"])
        self.assertNotIn("continued", json.dumps(strings))

    def test_spelling_indices_lines_and_comments(self):
        entries = features("ships.odf", SAMPLES["Data/odf/ships/probe.odf"])
        self.assertEqual(entries["key", "Weapon2"], [3])
        self.assertEqual(entries["key", "wEaPon17"], [5])
        self.assertEqual(family("key", "weapon45hardpoints23"), "weapon#hardpoints#")
        self.assertEqual(family("key", "A2FOField9"), "A2FOField#")
        self.assertEqual(family("class", "Species8472"), "Species8472")
        self.assertIn(("define", "Y"), features("a.h", b'//****\n#define Y 1\n//***/\n'))
        self.assertNotIn(("key", "fake"), features("a.h", b'/*\nfake = 1\n*/\n'))

    def test_indices_filter_out_literal_digits(self):
        for name, expected in (("A2FOAction001Slot3", ("001", "3")),
                               ("Species8472Slot12", ("12",)), ("sta64_head", ()),
                               ("Modules/A2FOBox000", ("000",))):
            self.assertEqual(subscripts(name, family("key", name)), expected)

    def test_tt_comments_and_implicit_asset_references(self):
        tt = (b'#include "base#1.tt" # after include\n# define FAKE 1\n'
              b'probe.odf 1 lab.odf# not an asset.odf\nship 0 # none\n')
        result = extract("test.tt", tt, {})
        self.assertEqual(result["refs"], [["include", "base#1.tt", [1]], ["odf", "probe.odf", [3]],
                                          ["odf", "lab.odf", [3]], ["odf", "ship", [4]]])
        self.assertFalse(result["notes"])
        definitions = (b'fireball="sparks"\nselfDestruct="null"\nphysicsFile="drift.odf"\n'
                       b'trekPhysicsFile="turn"\nshockwave="wave"\n')
        result = extract("test.odf", definitions, {})
        self.assertEqual(result["refs"], [["odf", "sparks", [1]], ["odf", "drift.odf", [3]],
                                          ["odf", "turn", [4]], ["odf", "wave", [5]]])
        self.assertIn(("sentinel", "selfDestruct=null"), features("test.odf", definitions))

    def test_preferences_report_only_shapes(self):
        s = b"sample [1] =\n  304\nsetupDetails = c0ffee\nprivate = 534543524554\nmap = private.bzn\n"
        result = extract("Settings.prf", s, {})
        self.assertEqual(result["schema"], "settings.prf/hex")
        self.assertIn(["encoded field", "setupDetails", "hex 3 bytes", None, [3]], result["features"])
        self.assertFalse(result["refs"])
        for value in ("c0ffee", "534543524554", "304", "private.bzn"):
            self.assertNotIn(value, json.dumps(result))

    def test_untrusted_inputs_and_encoding(self):
        self.assertEqual(extract("x.dsl", SAMPLES["Data/missions/testS.dsl"], {})["encoding"], "compiled PE")
        self.assertTrue(extract("x.dsr", b"launch()", {})["notes"])
        self.assertIn(("structure", "opaque"), features("x.dsl", b"MZ" + bytes(80)))
        self.assertIn(("version", "Lua chunk 5.3"), features("x.lua", b"\x1bLua\x53"))
        self.assertIn(("key", "Name"), features("x.ini", "Name=Test".encode("utf-16")))
        self.assertIn(("structure", "linker map"), features("link.map", b"Start Length Name Class\nX"))
        self.assertTrue(extract("x.xml", b'<!DOCTYPE r [<!ENTITY hack "bad">]><r>&hack;</r>', {})["notes"])
        self.assertTrue(extract("x.xml", b"<x><y>", {})["notes"])
        lua = b'-- foo()\n--[=[ f()\n]=]\nlocal v="bar()"\nobj:call([=[not_a_call()]=])\n'
        self.assertEqual(features("x.lua", lua), {("assignment", "v"): [4], ("call", "obj:call"): [5]})

    def test_archive_framing_including_newlines_and_whiteouts(self):
        source = io.BytesIO(b'{"index":0,"whiteout":true}\n{"index":2,"length":3}\nx\nz')
        self.assertEqual([data for _, data in frames(source)], [None, b"x\nz"])
        with self.assertRaises(NoInventory):
            list(frames(io.BytesIO(b'{"index":1,"length":7}\na')))

    def test_filtered_route_drains_a_large_mount(self):
        program = 'print("{}"); print("x" * 1024 * 1024)'
        with stream(sys.executable, "-c", program) as (header, _):
            self.assertEqual(header, {})

    def test_grade_is_per_profile(self):
        record = {"support": {"ignored": ["A1"], "status": {"A2": "no", "FO4": "parsed", "Roots": "yes"},
                              "verified": {"Roots": "bench"}}}
        self.assertEqual(record_status(record, "sta1classic")[0], IGNORED)
        self.assertEqual(record_status(record, "sta2classic")[0], MISSING)
        self.assertEqual(record_status(record, "fleetops4")[0], PARSED)
        self.assertEqual(record_status(record, "fo4"), (APPLIED, "bench"))
        self.assertEqual(record_status(record, "native")[0], UNKNOWN)


@unittest.skipUnless(READER.is_file(), "build --example legacy_formats to check the VFS bridge")
class MountedTests(unittest.TestCase):
    def setUp(self):
        self.work = tempfile.TemporaryDirectory()
        self.addCleanup(self.work.cleanup)
        self.home = Path(self.work.name)
        self.game = self.home / "Example"
        self.out = self.home / "local"
        for path, data in SAMPLES.items():
            self.put(path, data)
        self.put("Data/Mods/Parent/info.ini", b"[Mod]\nName=Parent\nstandalone=1\nParentMod=Absent\n")
        self.put("Data/Mods/Parent/odf/other/probe.odf", b"cost=5\n")
        self.put("Data/Mods/Parent/bzn/second.bzn", SAMPLES["Data/bzn/first.bzn"])
        self.put("Data/Mods/Child/info.ini", b"[Mod]\nName=Child\nParentMod=Parent\nignoreParentMaps=1\n")
        self.put("Data/Mods/Child/odf/other/probe.odf", b'#include "probe.odf"\nCost=1\n')
        self.put("Data/Mods/Child/odf/custom/probe.odf", b"Cost=2\n")
        self.put("Data/Mods/Broken/info.ini", b"[Mod]\nName=Broken\nParentMod=Missing\n")
        self.put("Data/Mods/Broken/lost.cfg", b"Unreachable=42\n")

    def put(self, path, data):
        dest = self.game / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)

    def run_cli(self, *args, out=None):
        with contextlib.redirect_stdout(io.StringIO()) as log:
            cli.main([str(p) for p in ("--reader", READER, "--out", out or self.out, *args)])
        return log.getvalue()

    def query(self, sql):
        db = sqlite3.connect(self.out / "inventory.sqlite")
        try:
            return db.execute(sql).fetchall()
        finally:
            db.close()

    def test_manifest_boundaries_and_reports(self):
        rows = list(discover(self.home))
        self.assertEqual({r.get("mod") for r in rows}, {None, "Child", "Parent", "Broken"})
        manifest = self.home / "routes.json"
        manifest.write_text(json.dumps(rows))
        with patch("legacy_inventory.evidence.rust_leads", return_value=({}, {})):
            self.run_cli("--manifest", manifest, "--compare-profiles")
        self.assertEqual(self.query("SELECT count(DISTINCT ext) FROM effective WHERE site=1"), [(16,)])
        self.assertEqual(self.query("SELECT count(*) FROM document WHERE schema='bzn/text'"), [(1,)])
        self.assertEqual(self.query("SELECT family FROM feature WHERE kind='version'"), [("2",)])
        self.assertEqual(self.query("SELECT count(*) FROM unresolved WHERE reason='missing lower ODF'"), [(0,)])
        paths = "SELECT path,rank,odf_rank FROM mount WHERE site=(SELECT id FROM site WHERE mod='Child')"
        self.assertEqual(self.query(paths + " AND path LIKE 'odf/%' ORDER BY 1,2"),
                         [("odf/custom/probe.odf", 0, 1), ("odf/other/probe.odf", 0, 0), ("odf/other/probe.odf", 1, 2)])
        self.assertFalse(self.query(paths + " AND path LIKE 'bzn/%'"))
        self.assertFalse(self.query(paths + " AND path='rts_cfg.h'"))
        self.assertEqual(self.query("SELECT count(*) FROM effective WHERE site=(SELECT id FROM site WHERE mod='Child') "
                                    "AND ext='odf'"), [(1,)])
        self.assertTrue(self.query("SELECT error FROM site WHERE mod='Broken'")[0][0])
        self.assertFalse(self.query("SELECT * FROM mount WHERE site=(SELECT id FROM site WHERE mod='Broken')"))
        self.assertEqual(self.query("SELECT count(*) FROM physical WHERE site=(SELECT id FROM site WHERE mod='Broken')"),
                         [(2,)])
        self.assertEqual(self.query("SELECT indices FROM observation WHERE indices IS NOT NULL "
                                    "AND lower(spelling) LIKE 'weapon%' ORDER BY indices"), [("17",), ("2",)])
        self.assertIn("odf,odf,key,weapon#,1,2,17,2", (self.out / "ranges.csv").read_text())
        self.assertTrue((self.out / "profiles.csv").exists())
        self.assertIn("depot.odf", self.run_cli("--report-only", "--list", "unresolved", "--format", ".TT"))
        self.assertIn("opaque", self.run_cli("--report-only", "--list", "unknown", "--format", "dsr"))
        self.assertIn("unknown layout", self.run_cli("--report-only", "--list", "diagnostics", "--format", "DSR"))
        self.assertTrue((self.out / "sites/001.md").is_file())

    def test_resume_retries_incomplete_route_and_checks_inputs(self):
        args = ["--discover", self.game, "--scan-only", "--resume"]
        original = cli.Census.scan
        visits = []

        def interrupt(census, row):
            original(census, row)
            visits.append(row["name"])
            if len(visits) == 2:
                raise InterruptedError

        with patch.object(cli.Census, "scan", interrupt), self.assertRaises(InterruptedError):
            self.run_cli(*args)
        self.assertEqual(len(visits), 2)
        self.assertFalse((self.out / "inventory.sqlite").exists())
        with self.assertRaisesRegex(ValueError, "different inputs"):
            self.run_cli(*args, "--format", "ini")
        self.run_cli(*args)
        self.assertEqual(self.query("SELECT count(*) FROM site"), [(4,)])
        self.assertEqual(self.query("SELECT completed FROM progress"), [(4,)])
        self.assertFalse((self.out / "inventory.partial.sqlite").exists())
        self.assertEqual(self.query("PRAGMA integrity_check"), [("ok",)])

    def test_cache_and_comparison(self):
        cache = self.home / "shared.sqlite"
        flags = ["--install", self.game, "--cache", cache, "--profile", "STA2classic", "--format", "h"]
        with patch("legacy_inventory.evidence.rust_leads", return_value=({}, {})):
            self.run_cli(*flags)
            self.assertEqual(self.query("SELECT reused,inspected FROM run"), [(0, 1)])
            self.put("Data/other.h", b"#define LIMIT 12\n")
            updated = self.home / "updated"
            self.run_cli(*flags, "--compare-commits", self.out, out=updated)
            report = json.loads((updated / "summary.json").read_text())
            self.assertEqual((report["reused"], report["inspected"]), (1, 1))
            self.assertIn(",h,physical,1,2,1", (updated / "changes.csv").read_text())
            self.assertIn("define,limit,sta2classic,", (updated / "feature_changes.csv").read_text())
            self.run_cli("--report-only", "--compare-commits", self.out, out=updated)
            resumed = json.loads((updated / "summary.json").read_text())
            self.assertEqual(resumed["filters"], report["filters"])
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                self.run_cli("--report-only", "--format", "odf", out=updated)
            self.put("Data/other.h", b"#define LIMIT 13\n")
            self.run_cli(*flags, "--scan-only")
            self.assertEqual(self.query("SELECT reused,inspected FROM run"), [(1, 1)])

    def test_physical_member_errors_are_retained(self):
        broken = self.home / "bad.fpq"
        broken.write_bytes(b"invalid")
        manifest = self.home / "detached.json"
        manifest.write_text(json.dumps([dict(name="detached", root=str(broken), group="physical")]))
        self.run_cli("--manifest", manifest, "--scan-only")
        self.assertTrue(self.query("SELECT error FROM container")[0][0])
        self.assertEqual(self.query("SELECT count(*) FROM mount"), [(0,)])

    def test_outside_game_only(self):
        with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
            self.run_cli("--install", self.game, "--scan-only", out=self.game / "Reports")
        self.assertFalse((self.game / "Reports").exists())


if __name__ == "__main__":
    unittest.main()
