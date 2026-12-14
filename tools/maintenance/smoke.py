"""Linux offline integration test with a real helper and a simulated browser."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
import zipfile


def check(binary):
    with tempfile.TemporaryDirectory() as td:
        data = Path(td)
        root = data / "maintenance"
        root.mkdir()
        session = root / "session-synthetic"
        session.mkdir()
        (session / "engine.log").write_text("Warning from /" + "home" + "/synthetic/data\npassword=secret\n")
        (session / "exit.json").write_text('{"outcome":"normal"}')
        # Stand in for a read-only install even when this test runs as root.
        (data / "bin").mkdir()
        (data / "bin/logs").write_text("do not replace")
        helper = data / "bin/sta64-maintenance"
        shutil.copy(binary,helper)
        opener = data / "xdg-open"
        opener.write_text('#!/bin/sh\nprintf "%s" "$1" > "$STA64_MAINTENANCE/url"\n')
        opener.chmod(0o700)
        env = dict(PATH=str(data)+os.pathsep+os.environ["PATH"], DISPLAY=":fixture",
                   STA64_SESSION=str(session),STA64_MAINTENANCE=str(root))
        with subprocess.Popen([helper,"report"],env=env) as client:
            try:
                for _ in range(200):
                    if (root / "url").exists():
                        break
                    time.sleep(.025)
                origin, key = (root / "url").read_text().split("/#")
                def api(path, body=None, auth=key):
                    request = urllib.request.Request(origin + "/" + path, json.dumps(body or {}).encode(),
                                                    headers={"Origin":origin,"X-Session":auth})
                    with urllib.request.urlopen(request,timeout=5) as response:
                        return json.load(response)
                try:
                    api("init",auth="invalid")
                except urllib.error.HTTPError as e:
                    assert e.code == 403
                else:
                    raise AssertionError("missing capability accepted")
                assert api("init")["exit"] == "normal"
                text = {"title":"Recovery", "description":"Keep this", "github":True, "contact":"omit"}
                api("leave", text)
                assert api("init")["draft"] == {"title":"Recovery","description":"Keep this"}
                api("discard")
                assert api("init")["draft"] is None
                assert "error" in api("approve")
                view = api("preview",{"category":"General feedback","title":"Offline","logs":True,"zip":True})
                assert "secret" not in str(view) and "synthetic/data" not in str(view)
                path = Path(api("approve")["path"])
                assert path.parent == data / "logs"
                assert api("approve")["path"] == str(path)
                assert api("init")["draft"] is None
                with zipfile.ZipFile(path) as z:
                    assert {k:z.read(k).decode() for k in z.namelist()} == view["local"]
                api("quiet")
                assert api("init")["settings"]["mode"] == "unexpected"
                api("close")
                assert client.wait(5) == 0
                # No browser and no network needed for preview or export.
                env["PATH"] = ""
                cli = [helper,"export",session.name,"--logs"]
                preview = subprocess.check_output(cli, env=env, text=True)
                assert "Warning from [private]" in preview and "synthetic/data" not in preview
                assert len(list((data/"logs").glob("*.zip"))) == 1
                saved = Path(subprocess.check_output(cli + ["--save"], env=env, text=True).strip())
                assert saved != path and saved.is_file()
                failure = subprocess.run([helper,"report"], env=env, text=True, capture_output=True, timeout=5)
                assert failure.returncode and "sessions and export" in failure.stderr
            finally:
                if client.poll() is None:
                    client.terminate()
    print("PASS: authenticated local preview, ZIP fallback, retry and preference persistence")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
