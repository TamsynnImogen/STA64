#!/usr/bin/env python3
"""Offline tests for refit_side.py (synthetic data only): python3 tools/pair/test_refit_side.py"""
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import refit_side as rs  # noqa: E402

PAIR = """\
; comment
[Scene]
Fog=0
Camera=orbit 1 2 3

[Marks]
Ordnance=1

[Pair]
Games=a2,roots
Duration=12
Frames=3,8
At=1 goto ship 2000 0 3200
At=1 goto turner 3200 0 2000
At=5 weapons ship on
a2.Race=federation
a2.Launch=-nointro a2_borg01
roots.Race=unitedfederation
roots.Size=1280x960
roots.Launch=-nointro -mod "STA2 Classic Mod" fulltech.bzn

[Object.ship]
Odf=fgalaxy
roots.Odf=fgalaxy2
a2.Heading=90
X=1
"""


class Ini(unittest.TestCase):
    def test_repeated_at_kept_in_order(self):
        p = rs.load_pair(PAIR, "a2")
        self.assertEqual(p.at, [(1.0, "goto ship 2000 0 3200"), (1.0, "goto turner 3200 0 2000"), (5.0, "weapons ship on")])
        self.assertEqual(p.frames, [3.0, 8.0])
        self.assertEqual(p.duration, 12.0)

    def test_game_overrides(self):
        a = rs.load_pair(PAIR, "a2")
        r = rs.load_pair(PAIR, "roots")
        self.assertEqual(a.size, (1280, 720))
        self.assertEqual(r.size, (1280, 960))
        self.assertEqual(a.race, "federation")
        self.assertEqual(r.race, "unitedfederation")
        self.assertEqual(a.launch, ["-nointro", "a2_borg01"])
        self.assertEqual(r.launch, ["-nointro", "-mod", "STA2 Classic Mod", "fulltech.bzn"])
        ra = rs.render_scene_ini(a)
        rr = rs.render_scene_ini(r)
        self.assertIn("Odf=fgalaxy\n", ra)
        self.assertIn("Heading=90", ra)
        self.assertIn("Odf=fgalaxy2", rr)
        self.assertNotIn("Odf=fgalaxy\n", rr)
        self.assertNotIn("Heading", rr)
        self.assertNotIn("roots.", ra)
        self.assertNotIn("a2.", rr)

    def test_render_scene_ini(self):
        ini = rs.render_scene_ini(rs.load_pair(PAIR, "a2"))
        self.assertNotIn("[Pair]", ini)
        self.assertNotIn("At=", ini)
        self.assertIn("[Scene]\nFog=0\nCamera=orbit 1 2 3\nRace=federation\n", ini)
        self.assertIn("[Marks]\nOrdnance=1\nSimTime=1\nState=250\n", ini)
        self.assertLess(ini.index("[Marks]"), ini.index("[Object.ship]"))

    def test_simtime_forced_and_state_kept(self):
        txt = "[Scene]\nFog=0\n[Marks]\nSimTime=0\nState=100\n[Pair]\nGames=a2\nDuration=10\n"
        ini = rs.render_scene_ini(rs.load_pair(txt, "a2"))
        self.assertIn("SimTime=1", ini)
        self.assertNotIn("SimTime=0", ini)
        self.assertIn("State=100", ini)
        self.assertNotIn("State=250", ini)

    def test_missing_marks_section_added(self):
        ini = rs.render_scene_ini(rs.load_pair("[Scene]\nFog=0\n[Object.x]\nOdf=a\n[Pair]\nGames=a2\nDuration=10\n", "a2"))
        self.assertIn("[Marks]\nSimTime=1\nState=250\n", ini)

    def test_refusals(self):
        with self.assertRaisesRegex(rs.PairError, "Armada I"):
            rs.load_pair(PAIR, "a1")
        with self.assertRaisesRegex(rs.PairError, "does not list"):
            rs.load_pair("[Pair]\nGames=a2\nDuration=10\n", "roots")


class Seconds(unittest.TestCase):
    def test_suffix_and_required_duration(self):
        p = rs.load_pair("[Pair]\nGames=a2\nDuration=12s\nFrames=2,5s\nAt=1.5s stop x\nroots.At=9 stop y\n", "a2")
        self.assertEqual((p.duration, p.frames, p.at), (12.0, [2.0, 5.0], [(1.5, "stop x")]))
        r = rs.load_pair("[Pair]\nGames=a2,roots\nDuration=3\nAt=1 stop x\nroots.At=9 stop y\n", "roots")
        self.assertEqual(r.at, [(1.0, "stop x")])  # a prefixed At= is no override
        with self.assertRaises(rs.PairError):
            rs.load_pair("[Pair]\nGames=a2\n", "a2")
        with self.assertRaises(rs.PairError):
            rs.load_pair("[Pair]\nGames=a2\nDuration=x\n", "a2")


class Marks(unittest.TestCase):
    TXT = """\
epoch 0x01dd72e7 0x8c5e6c41 1000
1000 ready t=0.7 objects=2
1010 state t=0.7 obj=a pos=1.0,0.0,2.0 hull=5.0
1100 cmd t=1.03 text=goto ship 2000 0 3200
1200 cmd t=1.50 text=pause
1300 cmd t=2.50 text=pause
1400 state t=2.75 obj=a
"""

    def test_parse(self):
        ms = rs.parse_marks(self.TXT)
        self.assertEqual(len(ms), 6)
        self.assertEqual(rs.ready_t(ms), 0.7)
        self.assertEqual(rs.latest_t(ms), 2.75)
        c = ms[2]
        self.assertEqual((c["kind"], c["t"], c["text"]), ("cmd", 1.03, "goto ship 2000 0 3200"))
        self.assertEqual(ms[1]["f"]["pos"], "1.0,0.0,2.0")

    def test_match_first_unused(self):
        ms = rs.parse_marks(self.TXT)
        got = rs.match_commands(ms, ["goto ship 2000 0 3200", "pause", "pause", "pause", "nothing"])
        self.assertEqual(got, [1.03, 1.5, 2.5, None, None])
        self.assertEqual(rs.rel(1.03, 0.7), 0.33)
        self.assertIsNone(rs.rel(None, 0.7))

    def test_command_list_lands_with_its_first_command(self):
        ms = rs.parse_marks("1100 cmd t=1.03 text=goto ship 2000 0 3200\n1101 cmd t=1.03 text=pause\n")
        self.assertEqual(rs.match_commands(ms, ["goto ship 2000 0 3200; pause"]), [1.03])
        # The list used up the `pause` mark: a later pause finds none.
        self.assertEqual(rs.match_commands(ms, ["goto ship 2000 0 3200; pause", "pause"]), [1.03, None])

    def test_rclick_refused_in_a_list(self):
        with self.assertRaises(rs.PairError):
            rs.load_pair(PAIR.replace("At=5 weapons ship on", "At=5 select ship; rclick turner"), "a2")

    def test_no_ready(self):
        self.assertIsNone(rs.ready_t(rs.parse_marks("5 state t=1.0\n")))


class RightClick(unittest.TestCase):
    def test_is_rclick_and_ui_center(self):
        self.assertTrue(rs.is_rclick("rclick moon"))
        self.assertFalse(rs.is_rclick("attack a b"))
        p = rs.load_pair(PAIR, "a2")
        self.assertEqual(p.ui_center, (640, 360))
        p = rs.load_pair(PAIR.replace("Duration=12", "Duration=12\nroots.UiCenter=600,500"), "roots")
        self.assertEqual(p.ui_center, (600, 500))

    def test_t_at_wall(self):
        # FILETIME of unix 1000.0 s: (1000 + 11644473600) * 1e7.
        ft = int((1000 + 11644473600) * 10**7)
        txt = "epoch 0x%08x 0x%08x 5000\n5000 state t=1.0\n6000 state t=2.0\n" % (ft >> 32, ft & 0xffffffff)
        marks, epochs = rs.parse_marks(txt), rs.parse_epochs(txt)
        self.assertEqual(epochs, [(5000, 1000.0)])
        self.assertAlmostEqual(rs.t_at_wall(marks, epochs, 1000.5), 1.5, places=3)
        self.assertIsNone(rs.t_at_wall(marks, epochs, 1002.0))


class Guards(unittest.TestCase):
    def test_out_in_checkout_refused(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, ".git"))
            os.makedirs(os.path.join(d, "bench", "pairs"))
            inside = os.path.join(d, "x", "out")
            self.assertEqual(rs.checkout_containing(inside), os.path.realpath(d))
            pf = os.path.join(d, "bench", "pairs", "p.ini")
            Path(pf).write_text("[Pair]\nGames=a2\nDuration=10\n")
            self.assertEqual(rs.main(["--pair", pf, "--game", "a1", "--out", inside]), 2)
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, ".git"))  # git but no bench/pairs
            self.assertIsNone(rs.checkout_containing(os.path.join(d, "out")))

    def test_main_refuses_checkout_out(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, ".git"))
            os.makedirs(os.path.join(d, "bench", "pairs"))
            pf = os.path.join(d, "bench", "pairs", "p.ini")
            Path(pf).write_text("[Pair]\nGames=a2\nDuration=10\n")
            self.assertEqual(rs.main(["--pair", pf, "--game", "a2", "--out", os.path.join(d, "o"), "--dry-run"]), 2)
            self.assertFalse(os.path.exists(os.path.join(d, "o")))

    def test_dry_run(self):
        with tempfile.TemporaryDirectory() as d:
            pf = os.path.join(d, "p.ini")
            Path(pf).write_text(PAIR)
            self.assertEqual(rs.main(["--pair", pf, "--game", "roots", "--out", os.path.join(d, "o"), "--dry-run"]), 0)


class Safety(unittest.TestCase):
    """Audio and the bench lock: every category muted, a Refit checkout without
    a private audio server refused, the lock shared and inherited from
    `tools/agent-cargo --bench`."""

    def test_mute_all_by_default(self):
        for game in ("a2", "roots"):
            a = rs.start_argv(rs.load_pair(PAIR, game))
            self.assertEqual(a[a.index("--mute") + 1], "music,voice,effects,interface")
        self.assertNotIn("--mute", rs.start_argv(rs.load_pair(PAIR, "a2"), ""))

    def test_refit_default(self):
        with patch.dict(os.environ, {"REFIT_ROOT": "/x/refit"}):
            self.assertEqual(rs.default_refit(), "/x/refit")
        with tempfile.TemporaryDirectory() as tmp, patch.dict(os.environ, {}, clear=True):
            os.environ["HOME"] = tmp
            self.assertEqual(rs.default_refit(), os.path.join(tmp, "Projects", "armada2-refit"))

    def test_refit_without_private_audio_refused(self):
        with tempfile.TemporaryDirectory() as d:
            refit = os.path.join(d, "refit")
            os.makedirs(os.path.join(refit, "testbench", "scene"))
            Path(refit, "a2test").write_text("")
            Path(refit, "testbench", "scene", "bench-setup.sh").write_text("")
            pf = os.path.join(d, "p.ini")
            Path(pf).write_text(PAIR)
            out = os.path.join(d, "o")
            lock = os.path.join(d, "bench.lock")
            argv = ["--pair", pf, "--game", "a2", "--out", out, "--refit", refit, "--lock", lock]
            with patch.object(rs, "Runner") as runner:
                self.assertEqual(rs.main(argv), 2)
                runner.assert_not_called()
            self.assertFalse(os.path.exists(lock))

    def test_one_game_slot_unless_set(self):
        self.assertEqual(rs.a2test_env({})["A2_SLOTS"], "1")
        self.assertEqual(rs.a2test_env({"A2_SLOTS": "2"})["A2_SLOTS"], "2")

    def test_inherited_lock_is_not_taken_again(self):
        with patch.dict(os.environ, {"STA64_BENCH_LOCK": "1"}):
            self.assertIsNone(rs.default_lock())
        with patch.dict(os.environ, {"STA64_BENCH_LOCK": "/x/bench.lock"}):
            self.assertEqual(rs.default_lock(), "/x/bench.lock")

    def test_lock_shared_beside_a_shared_holder(self):
        import fcntl
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "bench.lock")
            holder = os.open(path, os.O_WRONLY | os.O_CREAT)
            fcntl.flock(holder, fcntl.LOCK_SH)      # as `flock -s` in tools/agent-cargo --bench
            fd = rs.take_bench_lock(path, 0)
            self.assertIsNotNone(fd)
            os.close(fd)
            fcntl.flock(holder, fcntl.LOCK_UN)
            fcntl.flock(holder, fcntl.LOCK_EX)      # an exclusive holder: busy
            self.assertIsNone(rs.take_bench_lock(path, 0))
            os.close(holder)

    def test_inherited_lock_runs_without_taking_one(self):
        with tempfile.TemporaryDirectory() as d:
            refit = os.path.join(d, "refit")
            os.makedirs(os.path.join(refit, "testbench", "scene"))
            os.makedirs(os.path.join(refit, "testbench", "bench"))
            for f in ("a2test", "testbench/scene/bench-setup.sh", "testbench/bench/privaudio.py"):
                Path(refit, f).write_text("")
            pf = os.path.join(d, "p.ini")
            Path(pf).write_text(PAIR)
            argv = ["--pair", pf, "--game", "a2", "--out", os.path.join(d, "o"), "--refit", refit]
            with patch.dict(os.environ, {"STA64_BENCH_LOCK": "1"}), \
                    patch.object(rs, "take_bench_lock") as take, patch.object(rs, "Runner") as runner:
                runner.return_value.go.return_value = {}
                runner.return_value.say = Mock()
                self.assertEqual(rs.main(argv), 0)
                take.assert_not_called()
                self.assertEqual(runner.call_args[0][4], rs.MUTE_ALL)


class Driver(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.out = self.root / "results"
        (self.out / "frames").mkdir(parents=True)
        self.r = rs.Runner(rs.load_pair(PAIR, "roots"), tmp.name, str(self.out), 60)
        self.addCleanup(self.r.log.close)
        self.r.sid = "probe"
        self.r.exe = tmp.name
        self.r.marks_path = str(self.root / "Scene.marks")
        self.r.bench = Mock()
        self.r.say = Mock()

    def test_failed_scene_has_no_landing_time(self):
        for text, code in [("unsupported transport", 1), ("no answer", 0), ("", 0)]:
            self.r.bench.run.return_value = text, code, 0.2
            with self.assertRaisesRegex(rs.PairError, "probe: drive scene transport"):
                self.r.scene("transport x y")
            self.assertEqual(self.r.sent, [])
            self.assertEqual(self.r.answers, {})
            self.assertEqual(self.r.latency, 1.0)

    def test_failed_start_stops_only_the_new_session_even_with_an_id(self):
        self.r.bench.run.side_effect = [
            ("prior pair-roots", 0, 0.1),
            ("session probe", 2, 0.1),
            ("prior pair-roots\nprobe pair-roots", 0, 0.1),
            ("", 0, 0.1),
        ]
        with self.assertRaisesRegex(rs.PairError, "start failed"):
            self.r.go("synthetic input")
        self.r.bench.run.assert_called_with(["session", "stop", "probe"], 300)

    def test_failed_launch_keeps_logs_and_stops_its_session(self):
        def run(args, timeout):
            if args == rs.start_argv(self.r.p):
                return "session probe", 0, 1
            if args[:4] == ["drive", "--session", "probe", "launch"]:
                return "missing map", 1, 0.1
            return "", 0, 0.1

        self.r.bench.run.side_effect = run
        with patch.object(rs.subprocess, "run", return_value=Mock(returncode=0, stdout="", stderr="")), \
             patch.object(self.r, "find_files", return_value=str(self.root)), \
             patch.object(self.r, "wait_ready") as ready:
            with self.assertRaisesRegex(rs.PairError, "launch.*missing map"):
                self.r.go("synthetic input")
            ready.assert_not_called()
        self.assertEqual((self.out / "Scene.ini").read_text(), "synthetic input")
        self.r.bench.run.assert_any_call(["session", "stop", "probe"], 300)
        self.assertFalse((self.out / "refit.json").exists())

    def test_failed_pointer_move_never_clicks(self):
        self.r.bench.run.side_effect = [("< done", 0, 0.1), ("no pointer", 1, 0.1)]
        with patch.object(rs.time, "sleep"), self.assertRaisesRegex(rs.PairError, "move.*no pointer"):
            self.r.rclick("rclick ship")
        self.assertEqual(self.r.bench.run.call_count, 2)
        self.assertEqual(self.r.sent, ["camera on ship"])
        self.assertFalse(self.r.ui_wall)

    def test_failed_shot_cannot_reuse_a_previous_file(self):
        shot = self.root / "old.png"
        shot.write_bytes(b"previous")
        self.r.bench.run.side_effect = [("< done", 0, 0.1), (str(shot), 1, 0.1)]
        with self.assertRaisesRegex(rs.PairError, "shot pair-f2"):
            self.r.frame(2, 8)
        self.assertFalse((self.out / "frames/f2.png").exists())

    def test_missing_or_empty_shot_is_not_a_frame(self):
        (self.root / "empty.png").touch()
        for answer in ["missing.png", "empty.png", "no image"]:
            self.r.bench.run.side_effect = [("< done", 0, 0.1), (answer, 0, 0.1)]
            with self.assertRaisesRegex(rs.PairError, "frame 2 at t=8"):
                self.r.frame(2, 8)

    def test_relative_shot_path_uses_refit_working_directory(self):
        (self.root / "image one.png").write_bytes(b"synthetic")
        (self.root / "Scene.objects.jsonl").write_text("{}\n")
        done = ("< done", 0, 0.1)
        self.r.bench.run.side_effect = [done, ("image one.png", 0, 0.1), done, done]
        frame = self.r.frame(3, 8)
        self.assertEqual((self.out / frame["file"]).read_bytes(), b"synthetic")
        self.assertEqual(self.r.sent, ["pause", "objects", "resume"])


if __name__ == "__main__":
    unittest.main()
