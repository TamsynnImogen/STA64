"""Exercise the scenario driver's exit status without a Testbed checkout."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


@unittest.skipUnless(shutil.which("bash"), "play_scenarios.sh uses bash")
class ScenarioChecks(unittest.TestCase):
    def test_driver_requires_success_and_matching_evidence(self):
        with tempfile.TemporaryDirectory(prefix="scenario checks ") as tmp:
            root = Path(tmp)
            script = root / "tools/testbed/play_scenarios.sh"
            script.parent.mkdir(parents=True)
            shutil.copyfile(Path(__file__).with_name(script.name), script)
            cargo = root / "tools/agent-cargo"
            cargo.write_text(
                """#!/usr/bin/env bash
set -eu
while [[ $1 != --mission ]]; do shift; done
mission=$2
[[ $5 == --ticks && $6 == 18000 && $7 == --expect ]]
expected=win
if [[ $mission == tb_sandbox ]]; then expected=running; fi
[[ $8 == "$expected" ]]
if [[ $mission == tb_economy ]]; then
    case "$FAIL" in
        empty) exit 0 ;;
        start) echo "cannot start" >&2; exit 2 ;;
        wrong) mission=tb_other ;;
        late) echo "verified $mission $expected tick=12" >&2; exit 1 ;;
    esac
fi
echo "verified $mission $expected tick=18000" >&2
""",
                encoding="utf-8",
            )
            cargo.chmod(0o755)
            for failure in ["", "empty", "start", "wrong", "late"]:
                with self.subTest(failure=failure):
                    result = subprocess.run(
                        ["bash", script, root],
                        env={"PATH": os.environ["PATH"], "FAIL": failure},
                        text=True,
                        capture_output=True,
                    )
                    self.assertEqual(result.returncode, int(bool(failure)), result.stderr)
                    self.assertEqual(result.stdout.count(" win tick="), 10 if failure else 12)
                    self.assertEqual(result.stdout.count(" running tick=18000"), 1)
                    self.assertEqual(result.stderr.count("FAILED tb_economy"), 2 if failure else 0)
