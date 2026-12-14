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

import publish


def pair(directory, helper, tag):
    directory.mkdir()
    shutil.copy(helper, directory / "sta64-maintenance")
    engine = directory / "sta64"
    engine.write_text(f"""#!/bin/sh
echo {tag} >> "$STA64_MAINTENANCE/trace"
if [ {tag} = broken ]; then exit 42; fi
touch "$STA64_SESSION/ready"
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
        for tag, version in (("working","2.0.0"), ("broken","3.0.0")):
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
            directory.rename(root / digest)
            (root / "next.json").write_text(json.dumps(digest))
            run()
            if tag == "working":
                working = digest
            assert json.loads((root / "versions.json").read_bytes())[0] == working
        (root / "next.json").write_text('"base"')
        run()
        assert json.loads((root / "versions.json").read_bytes())[0] == "base"
        trace = (root / "trace").read_text().splitlines()
        assert trace == ["original","working","working","broken","working","working","original"], trace
        print("PASS: working trial, startup failure, automatic fallback and manual rollback")


if __name__ == "__main__":
    smoke(Path(sys.argv[1]),Path(sys.argv[2]))
