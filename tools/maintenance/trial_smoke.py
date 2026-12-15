"""Linux-only synthetic launch, successful trial, failed trial and rollback.

Use a disposable private key and a helper compiled against its public half.
Never run this with real signing material.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

import publish


def pair(directory, helper, tag):
    directory.mkdir()
    shutil.copy(helper, directory / "sta64-maintenance")
    engine = directory / "sta64"
    engine.write_text(f"""#!/bin/sh
echo {tag} >> "$STA64_MAINTENANCE/trace"
if [ {tag} = broken ]; then
    mkdir "$STA64_MAINTENANCE/session-sentinel"
    touch "$STA64_MAINTENANCE/session-sentinel/pending"
    exit 42
fi
cp "$STA64_SESSION/session.json" "$STA64_SESSION/ready"
if [ {tag} = mismatch ]; then echo '{{"version":"wrong"}}' > "$STA64_SESSION/ready"; fi
sleep 0.3
""")
    engine.chmod(0o700)


def smoke(binary, private_key):
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp)
        root = base / "maintenance"
        root.mkdir()
        (root / "settings.json").write_text('{"mode":"manual","check":false,"mod_check":false}')
        pair(base / "original", binary, "original")
        bootstrap = base / "original/sta64-maintenance"
        env = dict(PATH=os.environ["PATH"], DISPLAY=":fixture", STA64_BOOTSTRAP=str(bootstrap),
                   STA64_MAINTENANCE=str(root))
        def run():
            subprocess.run([bootstrap,"run"], env=env,timeout=25,check=True)
        scoped = root / "installations" / hashlib.sha256(os.fsencode(bootstrap.resolve())).hexdigest()
        scoped.mkdir(parents=True)
        version = subprocess.check_output([bootstrap, "--version"], env=env, text=True).strip()
        # A blocked UI cache must not decide whether a trial is committed
        # or whether the previous engine can be relaunched.
        (scoped / "status.json").mkdir()
        sentinel = root / "save"
        sentinel.write_bytes(b"keep")
        working = "base"
        def queue(target, previous):
            (scoped / "next.json").write_text(json.dumps(dict(id=target, queued=int(time.time()), **{"from":previous})))
        for tag in ("working", "broken", "mismatch"):
            directory = root / tag
            pair(directory, binary, tag)
            package = directory / "package.zip"
            publish.package(directory,"linux-x86_64",package)
            digest = hashlib.sha256(package.read_bytes()).hexdigest()
            data = [{"id":"sta64","target":"linux-x86_64","version":version,
                     "url":"https://example.invalid/update","size":package.stat().st_size,
                     "sha256":digest,"notes":tag}]
            releases = directory / "test.json"
            releases.write_text(json.dumps(data))
            publish.sign(releases,private_key,directory / "catalogue.json")
            directory.rename(scoped / digest)
            queue(digest, working)
            run()
            if tag != "working":
                # Even manual mode consumes abandoned sessions on a normal start.
                # The immediate rollback must skip that scan until the next boot.
                sentinel_session = root / "session-sentinel"
                assert (sentinel_session / "pending").exists() == (tag == "broken")
                sessions = [s for s in root.glob("session-*") if s != sentinel_session]
                assert all((s / "exit.json").is_file() and not (s / "pending").exists()
                           for s in sessions)
                exits = [json.loads((s / "exit.json").read_bytes()) for s in sessions]
                if tag == "broken":
                    assert any(e["exit_code"] == 42 and e["trial_failure"] == "exited before confirmation"
                               for e in exits)
                else:
                    assert any(e.get("trial_failure") == "build identity mismatch" for e in exits)
            if tag == "working":
                working = digest
            assert json.loads((scoped / "versions.json").read_bytes())[0] == working
        queue("base", working)
        run()
        assert json.loads((scoped / "versions.json").read_bytes())[0] == "base"
        trace = (root / "trace").read_text().splitlines()
        assert trace == ["original","working","working","broken","working","working","mismatch","working","working","original"], trace
        queue(working, "base")
        run()
        assert json.loads((scoped / "versions.json").read_bytes())[0] == working
        # Keep the signed bytes valid but make the selected helper unlaunchable.
        (scoped / working / bootstrap.name).chmod(0o600)
        run()
        assert json.loads((scoped / "versions.json").read_bytes())[0] == "base"
        assert (root / "trace").read_text().splitlines() == trace + ["original", "working", "original"]
        assert sentinel.read_bytes() == b"keep"
        print("PASS: blocked status, startup failure, rollback and unavailable helper")


if __name__ == "__main__":
    smoke(Path(sys.argv[1]),Path(sys.argv[2]))
