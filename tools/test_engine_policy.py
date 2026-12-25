"""Build the production engine modules as a Rust test with no Bevy externs.

Run directly from the workspace root. Cargo emits the precise library paths
for this build, even when several profiles share a target directory.
"""

import json
import os
from pathlib import Path
import subprocess
import tempfile


def main():
    root = Path(__file__).resolve().parents[1]
    command = ["tools/agent-cargo", "build", "--locked", "--message-format=json-render-diagnostics",
               "-p", "sta_content", "-p", "sta_sim"]
    result = subprocess.run(command, cwd=root, stdout=subprocess.PIPE, text=True, check=True)
    libs = {}
    for line in result.stdout.splitlines():
        msg = json.loads(line)
        if msg["reason"] != "compiler-artifact":
            continue
        name = msg["target"]["name"]
        if name in ("sta_content", "sta_sim"):
            for filename in msg["filenames"]:
                if filename.endswith(".rlib"):
                    libs[name] = Path(filename)
    with tempfile.TemporaryDirectory() as tmp:
        binary = Path(tmp) / ("engine-tests.exe" if os.name == "nt" else "engine-tests")
        test = ["rustc", "--test", "--edition=2024", "crates/sta64_shared/src/engine/mod.rs",
                "-o", binary, "-A", "dead_code"]
        # The standalone harness has no game client calling the remaining APIs.
        for name in ("sta_content", "sta_sim"):
            lib = libs[name]
            test.extend(["--extern", f"{name}={lib}"])
        test.extend(["-L", f"dependency={libs['sta_sim'].parent / 'deps'}"])
        subprocess.run(test, cwd=root, check=True)
        subprocess.run([binary], cwd=root, check=True)


if __name__ == "__main__":
    main()
