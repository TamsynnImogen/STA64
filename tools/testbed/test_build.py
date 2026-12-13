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
