"""Exercise the shell script's failure handling with synthetic mods and no signing key."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


@unittest.skipUnless(shutil.which("bash") and shutil.which("cpio"), "build.sh uses bash and cpio")
class BuildChecks(unittest.TestCase):
    def test_missing_assets_stop_both_staging_and_packed_checks(self):
        with tempfile.TemporaryDirectory(prefix="testbed checks ") as tmp:
            root = Path(tmp)
            script = root / "tools/testbed/build.sh"
            script.parent.mkdir(parents=True)
            shutil.copyfile(Path(__file__).with_name("build.sh"), script)
            mod = root / "src/mods/Trial"
            mod.mkdir(parents=True)
            (mod / "info.ini").write_text("standalone=1\n", encoding="utf-8")
            # The real checker reports a missing sound but returns success unless strict.
            cargo = root / "tools/agent-cargo"
            cargo.write_text(
                """#!/usr/bin/env bash
set -eu
case " $* " in
  *" testbed_check "*)
    case " $* " in
      *"/$FAIL_STAGE Trial "*" --strict "*) echo 'missing sound: synthetic'; exit 1;;
    esac;;
  *" pack "*)
    while [[ $1 != pack ]]; do shift; done
    : > "$3";;
esac
""",
                encoding="utf-8",
            )
            cargo.chmod(0o755)
            for stage in ["none", "root", "check"]:
                with self.subTest(stage=stage):
                    out = root / ("out " + stage)
                    result = subprocess.run(
                        ["bash", script, root / "src", out],
                        env={"PATH": os.environ["PATH"], "FAIL_STAGE": stage},
                        text=True, capture_output=True,
                    )
                    self.assertEqual(result.returncode, int(stage != "none"), result.stderr)
                    self.assertEqual("missing sound: synthetic" in result.stdout, stage != "none")
                    self.assertEqual((out / "dist/Trial.sta").is_file(), stage != "root")


@unittest.skipUnless(shutil.which("bash") and shutil.which("zip"), "bundle.sh needs bash and zip")
class BundleChecks(unittest.TestCase):
    def test_requires_and_hashes_the_desktop_pair(self):
        import hashlib
        import zipfile

        for suffix in ("", ".exe"):
            with self.subTest(suffix=suffix), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                mods = root / "build/check/Data/Mods"
                for suffix_name in ("", "_Combat", "_Defence", "_Behaviour", "_Economy",
                                    "_Production", "_Fleet", "_Sandbox"):
                    folder = mods / ("STA64Testbed" + suffix_name)
                    folder.mkdir(parents=True)
                    (folder / "info.ini").write_bytes(b"fixture")
                    (folder / (folder.name + ".sta")).write_bytes(b"archive")
                (mods / "unexpected").write_bytes(b"omit")
                (root / "CREDITS.md").write_text("Fixture", encoding="utf-8")
                engine = root / ("sta64" + suffix)
                engine.write_bytes(b"game")
                helper = root / ("sta64-maintenance" + suffix)
                args = ["bash", Path(__file__).with_name("bundle.sh"), root, engine, "fixture"]
                result = subprocess.run(args, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(helper.name, result.stderr)
                helper.write_bytes(b"helper")
                child = mods / "STA64Testbed_Combat/STA64Testbed_Combat.sta"
                child.unlink()
                for missing in (child, mods / "STA64Testbed/info.ini"):
                    missing.unlink(missing_ok=True)
                    for empty in (False, True):
                        if empty:
                            missing.touch()
                        failed = subprocess.run(args, capture_output=True, text=True)
                        self.assertNotEqual(failed.returncode, 0)
                        self.assertIn(missing.name, failed.stderr)
                        self.assertFalse((root / "dist").exists())
                    missing.write_bytes(b"fixture")
                subprocess.run(args, check=True, capture_output=True)
                archive, = (root / "dist").glob("*.zip")
                with zipfile.ZipFile(archive) as bundle:
                    self.assertEqual(sum(f.endswith(".sta") for f in bundle.namelist()), 8)
                    self.assertFalse(any(f.endswith("/unexpected") for f in bundle.namelist()))
                    checks = bundle.read(archive.stem + "/SHA256SUMS").decode()
                    for path in (engine, helper):
                        name = archive.stem + "/" + path.name
                        data = bundle.read(name)
                        self.assertEqual(data, path.read_bytes())
                        self.assertIn(hashlib.sha256(data).hexdigest() + "  ./" + path.name, checks)
                        if not suffix:
                            self.assertTrue((bundle.getinfo(name).external_attr >> 16) & 0o111)

                if not suffix:
                    stage = root / "dist" / archive.stem
                    program = stage / "sta64"
                    program.write_text('#!/bin/sh\nprintf "%s\\n" "$@"\n')
                    launcher = stage / "run-testbed.sh"
                    for group in ("Combat", "Defence", "Behaviour", "Economy",
                                  "Production", "Fleet", "Sandbox"):
                        launch = [launcher] + ([] if group == "Sandbox" else [group])
                        output = subprocess.check_output(launch, text=True)
                        self.assertIn("STA64Testbed_" + group, output.splitlines())
                    for relative in (child, mods / "STA64Testbed/info.ini"):
                        file = stage / relative.relative_to(root / "build/check")
                        file.unlink()
                        result = subprocess.run([launcher, "Combat"], capture_output=True, text=True)
                        self.assertNotEqual(result.returncode, 0)
                        self.assertIn(file.name, result.stderr)
                        self.assertFalse(result.stdout)
                        file.write_bytes(b"fixture")
