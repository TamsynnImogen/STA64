"""Read-only, framed access to STA64's VFS and document readers."""

import csv
import hashlib
import json
import sqlite3
import subprocess
import sys
import tempfile
import zlib
from contextlib import contextmanager
from pathlib import Path

from . import extract

ROOT = Path(__file__).resolve().parents[2]
LIMIT = 128 * 1024 * 1024


def dump(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def modules():
    with (ROOT / "docs/A2FO_FIELDS.csv").open(encoding="utf-8-sig") as f:
        return sorted({row["Module"].strip().lower() for row in csv.DictReader(f)
                       if row["Module"].replace("_", "").isalnum()})


class NoInventory(Exception):
    """The engine rejected a mount or an archive could not be read."""


@contextmanager
def stream(reader, *args):
    # A failed mount can emit more than one pipe buffer of warnings.
    with tempfile.TemporaryFile() as err, subprocess.Popen(
        [reader, *args], stdout=subprocess.PIPE, stderr=err,
    ) as proc:
        try:
            first = proc.stdout.readline()
            if not first:
                proc.wait()
                err.seek(0)
                message = err.read().decode(errors="replace").strip()
                raise NoInventory(message or f"reader exited with status {proc.wait()}")
            yield json.loads(first), proc.stdout
            # A profile filter can reject a route after the header. Drain
            # the remaining stream before waiting for a blocked writer.
            while proc.stdout.read(65536):
                pass
            if proc.wait():
                err.seek(0)
                raise NoInventory(err.read().decode(errors="replace").strip() or "failed partway through stream")
        finally:
            if proc.poll() is None:
                proc.kill()


def frames(channel):
    for line in channel:
        member = json.loads(line)
        length = member.get("length")
        data = None
        if length is not None:
            if length < 0 or length > LIMIT:
                raise NoInventory("invalid member length")
            data = channel.read(length)
            if len(data) != length:
                raise NoInventory(f"truncated frame {member['index']}")
        yield member, data


class Inspector:
    """Cache only structured observations. A binary or extraction change invalidates the cache."""

    def __init__(self, reader, cache):
        self.reader = reader.resolve(strict=True)
        inputs = self.reader, Path(extract.__file__), ROOT / "tools/data_inventory.py", Path(__file__)
        self.version = hashlib.sha256("".join(map(digest, inputs)).encode()).hexdigest()
        self.cache = sqlite3.connect(cache)
        self.cache.execute("PRAGMA cache_size=-24576")
        self.cache.execute("PRAGMA synchronous=NORMAL")
        self.cache.execute("""CREATE TABLE IF NOT EXISTS probe(
            version TEXT, context TEXT, sha256 TEXT, value BLOB,
            PRIMARY KEY(version,context,sha256))""")
        self.proc = None
        self.hits = self.misses = 0

    def __enter__(self):
        return self

    def __exit__(self, *_):
        if self.proc is not None:
            self.proc.stdin.close()
            self.proc.stdout.close()
            self.proc.wait()
        self.cache.commit()
        self.cache.close()

    def probe(self, path, data, sha):
        key = self.version, extract.schema(path), sha
        cached = self.cache.execute(
            "SELECT value FROM probe WHERE version=? AND context=? AND sha256=?", key,
        ).fetchone()
        if cached:
            self.hits += 1
            return json.loads(zlib.decompress(cached[0]))
        self.misses += 1
        if self.proc is None:
            self.proc = subprocess.Popen([self.reader, "--inspect"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            self.proc.stdin.write((dump([path, len(data)]) + "\n").encode())
            self.proc.stdin.write(data)
            self.proc.stdin.flush()
            response = self.proc.stdout.readline()
            if not response:
                raise BrokenPipeError
        except BrokenPipeError:
            raise RuntimeError(f"reader stopped while probing {path!r} ({sha})") from None
        record = extract.extract(path, data, json.loads(response))
        self.cache.execute("INSERT OR REPLACE INTO probe VALUES(?,?,?,?)", (*key, zlib.compress(dump(record).encode(), 2)))
        if self.misses % 500 == 0:
            self.cache.commit()
        return record


def child(root, name):
    if not root.is_dir():
        return None
    return next((p for p in root.iterdir() if p.name.lower() == name.lower() and p.is_dir()), None)


def mod_root(root, mod):
    if not mod:
        return root
    if mod in (".", "..") or "/" in mod or "\\" in mod:
        raise ValueError(f"expected a single mod directory name, got {mod!r}")
    folder = child(child(root, "Data") or root, "Mods")
    return (child(folder, mod) if folder else None) or (folder or root / "Mods") / mod


def discover(root):
    """Offer each host and each mod as separate routes. The engine decides mountability."""
    import os
    if not root.is_dir():
        raise ValueError(f"no such directory {root}")
    for parent, dirs, files in os.walk(root, onerror=lambda e: print(e, file=sys.stderr)):
        path = Path(parent)
        names = {s.lower() for s in files}
        if not (names & {"armada.exe", "armada2.exe", "fleetops.exe", "packages.ini", "rts_cfg.h"}
                or any(s.endswith((".zfs", ".fpq", ".sta")) for s in names)):
            dirs.sort()
            continue
        yield {"name": str(path), "root": str(path)}
        folder = child(child(path, "Data") or path, "Mods")
        if folder:
            for p in sorted(folder.iterdir()):
                if p.is_dir() and not p.is_symlink():
                    yield {"name": f"{path} / {p.name}", "root": str(path), "mod": p.name}
        # Data inside an identified host is the same host. Keep searching siblings.
        dirs[:] = sorted(d for d in dirs if d.lower() not in ("data", "mods"))
