"""Build a normalized private SQLite database of physical and mounted content."""

import hashlib
import stat
from concurrent.futures import ThreadPoolExecutor
from itertools import islice
import json
import os
import struct
import sys
from pathlib import Path

from .extract import ARCHIVES, family, parts, schema, subscripts
from .reader import LIMIT, NoInventory, child, dump, frames, mod_root, modules, stream

SCHEMA = """
CREATE TABLE site(id INTEGER PRIMARY KEY, name TEXT UNIQUE, root TEXT, mod TEXT, category TEXT,
    note TEXT, profile TEXT, metadata TEXT, error TEXT);
CREATE TABLE engine(site INTEGER, path TEXT, sha256 TEXT, file_version TEXT, product_version TEXT);
CREATE TABLE document(id INTEGER PRIMARY KEY, sha256 TEXT, context TEXT, ext TEXT, schema TEXT,
    encoding TEXT, reader TEXT, records INTEGER, warnings INTEGER, error TEXT, details TEXT,
    UNIQUE(sha256,context));
CREATE TABLE feature(id INTEGER PRIMARY KEY, ext TEXT, schema TEXT, kind TEXT, family TEXT,
    UNIQUE(ext,schema,kind,family));
CREATE TABLE observation(document INTEGER, feature INTEGER, spelling TEXT, syntax TEXT, parsed INTEGER,
    locations TEXT, occurrences INTEGER, indices TEXT);
CREATE TABLE reference(document INTEGER, kind TEXT, target TEXT, locations TEXT, occurrences INTEGER);
CREATE TABLE diagnostic(document INTEGER, message TEXT, locations TEXT);
CREATE TABLE file(id INTEGER PRIMARY KEY, path TEXT, entry INTEGER, member TEXT, ext TEXT,
    size INTEGER, document INTEGER, error TEXT, UNIQUE(path,entry));
CREATE TABLE physical(site INTEGER, file INTEGER, PRIMARY KEY(site,file)) WITHOUT ROWID;
CREATE TABLE container(path TEXT PRIMARY KEY, metadata TEXT, error TEXT);
CREATE TABLE mask(path TEXT, entry INTEGER, member TEXT);
CREATE TABLE problem(site INTEGER, path TEXT, message TEXT);
CREATE TABLE mount(site INTEGER, path TEXT, rank INTEGER, layer INTEGER, file INTEGER, odf_rank INTEGER,
    hidden_by TEXT, PRIMARY KEY(site,path,rank)) WITHOUT ROWID;
CREATE TABLE asset(site INTEGER, path TEXT, PRIMARY KEY(site,path)) WITHOUT ROWID;
CREATE VIEW visible AS SELECT m.*, f.ext, f.document, f.error
    FROM mount m JOIN file f ON f.id=m.file WHERE m.rank=0;
CREATE VIEW effective AS SELECT * FROM visible v WHERE ext NOT IN ('odf','list') OR odf_rank=0
    OR (path='events.odf' AND NOT EXISTS (
        SELECT 1 FROM asset a WHERE a.site=v.site AND a.path='events.dat'));
CREATE VIEW source AS SELECT e.site,e.path,e.file,e.document,o.feature,o.spelling,o.syntax,o.parsed,
    o.locations,o.occurrences,o.indices FROM effective e JOIN observation o ON o.document=e.document;
"""
INDEXES = """
CREATE INDEX observation_by_doc ON observation(document);
CREATE INDEX reference_by_doc ON reference(document);
CREATE INDEX diagnostic_by_doc ON diagnostic(document);
CREATE INDEX file_by_doc ON file(document);
CREATE INDEX mount_origin ON mount(file);
CREATE INDEX physical_by_file ON physical(file);
"""

HOST_FILES = {"armada.exe", "armada2.exe", "armadal.exe", "fleetops.exe", "fleetopshook.dll",
              "a2foextensions.dll"}


def versions(data):
    key = "VS_VERSION_INFO\0".encode("utf-16-le")
    start = data.find(key)
    pos = (start + len(key) + 3) & ~3
    if start == -1 or data[pos:pos + 4] != b"\xbd\x04\xef\xfe" or pos + 24 > len(data):
        return None, None
    words = struct.unpack_from("<8H", data, pos + 8)
    return tuple(".".join(str(words[i + j]) for j in (1, 0, 3, 2)) for i in (0, 4))


def locations(values):
    return ",".join(map(str, values))


def relative(path):
    # Physical scans can begin above the installation, e.g. at a backup folder.
    low = path.lower().replace("\\", "/")
    if low.endswith("/events.odf") and not any(
        f"/{prefix}/" in "/" + low for prefix in ("addon", "odf")
    ):
        return "events.odf"
    for directory in ("techtree", "missions", "ai"):
        index = low.rfind(f"/{directory}/")
        if index >= 0:
            return path[index + 1:]
    return path


def small_file(item):
    """Keep at most 64 small reads in flight. Larger inputs go to the serial path."""
    path, _ = item
    try:
        info = os.stat(path)
        if not stat.S_ISREG(info.st_mode):
            return None, "not a regular file"
        if info.st_size > 131072:
            return None, None
        with open(path, "rb") as f:
            data = f.read(info.st_size + 1)
        if len(data) != info.st_size:
            return None, "file changed during scan"
        return data, None
    except OSError as ex:
        return None, str(ex)


class Census:
    def __init__(self, db, inspector, formats, profiles, resume=False):
        self.db, self.inspector = db, inspector
        if not resume:
            self.db.executescript(SCHEMA)
        self.formats, self.profiles = formats, profiles
        self.features = {}
        self.modules = modules()
        self.current = 0
        self.walked = set()
        if resume:
            self.features = {tuple(row[1:]): row[0] for row in db.execute("SELECT * FROM feature")}
            for root, mod in db.execute("SELECT root,mod FROM site"):
                self.walked.add(mod_root(Path(root), mod))

    def problem(self, path, message):
        self.db.execute("INSERT INTO problem VALUES (?,?,?)", (self.current, str(path), str(message)))

    def document(self, path, data):
        sha = hashlib.sha256(data).hexdigest()
        context = schema(path)
        cached = self.db.execute("SELECT id FROM document WHERE sha256=? AND context=?", (sha, context)).fetchone()
        if cached:
            return cached[0]
        ext = parts(path)[2]
        result = self.inspector.probe(path, data, sha)
        kind, native = result["schema"], result["reader"]
        doc = self.db.execute("INSERT INTO document VALUES(NULL,?,?,?,?,?,?,?,?,?,?)", (
            sha, context, ext, kind, result["encoding"], native.get("reader"), native.get("records"),
            native.get("warnings"), native.get("error"), dump(native.get("details")),
        )).lastrowid
        observed = []
        for role, spelling, syntax, parsed, lines in result["features"]:
            canonical = family(role, spelling)
            key = ext, kind, role, canonical.lower() if ext not in ("xml", "lua") else canonical
            if key not in self.features:
                self.features[key] = self.db.execute("INSERT INTO feature VALUES(NULL,?,?,?,?)", key).lastrowid
            indices = locations(subscripts(spelling, canonical)) or None
            # Binary tags use the first byte offset plus a count to avoid
            # storing every vector of every map as an independent location.
            count = native["details"]["record_types"][spelling][0] if role == "binary tag" else len(lines)
            observed.append((doc, self.features[key], spelling, syntax, parsed, locations(lines), count, indices))
        self.db.executemany("INSERT INTO observation VALUES(?,?,?,?,?,?,?,?)", observed)
        self.db.executemany("INSERT INTO reference VALUES(?,?,?,?,?)", (
            (doc, role, target, locations(lines), len(lines)) for role, target, lines in result["refs"]))
        self.db.executemany("INSERT INTO diagnostic VALUES(?,?,?)", (
            (doc, msg, locations(lines)) for msg, lines in result["notes"]))
        return doc

    def add_file(self, path, logical, entry=-1, data=None, size=None, error=None):
        ext = parts(logical)[2]
        if ext not in self.formats:
            return
        doc = None
        if not error:
            try:
                if entry < 0 and data is None:
                    fileinfo = os.stat(path)
                    if not stat.S_ISREG(fileinfo.st_mode):
                        raise ValueError("not a regular file")
                    size = fileinfo.st_size
                    if size > LIMIT:
                        raise ValueError(f"file exceeds {LIMIT} byte reader limit")
                    with open(path, "rb") as f:
                        data = f.read(size + 1)
                    if len(data) != size:
                        raise ValueError("file changed during scan")
                if data is None:
                    raise ValueError("no member payload")
                doc = self.document(relative(logical), data)
            except (OSError, ValueError) as ex:
                error = str(ex)
        if error:
            self.problem(path, f"{logical} {error}")
        return self.db.execute("INSERT INTO file VALUES(NULL,?,?,?,?,?,?,?)", (
            path, entry, logical if entry >= 0 else None, ext, size, doc, error,
        )).lastrowid

    def archive(self, path):
        if self.db.execute("SELECT 1 FROM container WHERE path=?", (path,)).fetchone():
            return
        metadata, error = None, None
        try:
            with stream(self.inspector.reader, "--archive", path) as (header, channel):
                metadata = dump(header)
                for item, payload in frames(channel):
                    i, name = item["index"], item.get("name")
                    if item.get("whiteout"):
                        self.db.execute("INSERT INTO mask VALUES(?,?,?)", (path, i, name))
                    elif not name:
                        self.problem(path, f"entry {i} " + item.get("error", "unnamed member"))
                    else:
                        self.add_file(path, name, i, payload, item["size"], item.get("error"))
        except NoInventory as ex:
            error = str(ex)
            self.problem(path, error)
        self.db.execute("INSERT INTO container VALUES(?,?,?)", (path, metadata, error))

    def origin(self, path, entry, logical):
        path = os.path.abspath(path)
        if entry is not None:
            self.archive(path)
        row = self.db.execute("SELECT id FROM file WHERE path=? AND entry=?",
                              (path, -1 if entry is None else entry)).fetchone()
        if row:
            return row[0]
        if entry is None:
            return self.add_file(path, logical)
        self.problem(path, f"unreadable mounted member {entry} for {logical}")
        return self.add_file(path, logical, entry, error="no readable archive member")

    def physical_inputs(self, tree, root):
        for base, dirs, names in tree:
            dirs.sort()
            for name in sorted(names):
                ext = name.rpartition(".")[2].lower()
                if ext not in self.formats and ext not in ARCHIVES:
                    continue
                path = os.path.join(base, name)
                if ext in ARCHIVES:
                    if os.path.isfile(path):
                        self.archive(path)
                    else:
                        self.problem(path, "skipped non-regular archive")
                elif not self.db.execute("SELECT 1 FROM file WHERE path=? AND entry=-1", (path,)).fetchone():
                    yield path, os.path.relpath(path, root)

    def physical(self, root):
        if not root.exists():
            self.problem(root, "missing physical root")
            return
        nested = root.is_dir()
        prefix = str(root) + (os.sep if nested else "")
        if not any(root == seen or seen in root.parents for seen in self.walked):
            def error(ex):
                self.problem(ex.filename, ex)
            tree = os.walk(root, onerror=error) if nested else [(root.parent, [], [root.name])]
            entries = self.physical_inputs(tree, root if nested else root.parent)
            # Reading many small loose files is latency bound. Commit the results
            # in lexical order so ids and examples don't depend on scheduling.
            with ThreadPoolExecutor(max_workers=6) as pool:
                while batch := list(islice(entries, 64)):
                    for (path, logical), (data, error) in zip(batch, pool.map(small_file, batch)):
                        size = len(data) if data is not None else None
                        self.add_file(path, logical, data=data, size=size, error=error)
            self.walked.add(root)
        if nested:
            # Keys use binary collation. This half-open range also works for paths with '%' or '_'.
            self.db.execute("""INSERT INTO physical SELECT ?,id FROM file
                WHERE path>=? AND path<?""", (self.current, prefix, prefix[:-1] + chr(ord(os.sep) + 1)))
        else:
            self.db.execute("INSERT INTO physical SELECT ?,id FROM file WHERE path=?", (self.current, prefix))

    def engines(self, root):
        if not root.is_dir():
            return
        for folder in {root, child(root, "Data") or root}:
            for p in sorted(folder.iterdir()):
                if p.name.lower() not in HOST_FILES or not p.is_file():
                    continue
                try:
                    if p.stat().st_size > LIMIT:
                        raise OSError("host file exceeds size limit")
                    data = p.read_bytes()
                    self.db.execute("INSERT INTO engine VALUES(?,?,?,?,?)", (
                        self.current, str(p), hashlib.sha256(data).hexdigest(), *versions(data)))
                except OSError as ex:
                    self.problem(p, ex)

    def mounted(self, channel):
        assets = []
        for line in channel:
            value = json.loads(line)
            path = value.get("asset") or value["path"]
            assets.append((self.current, path))
            if len(assets) >= 4096:
                self.db.executemany("INSERT INTO asset VALUES(?,?)", assets)
                assets.clear()
            if "origins" not in value or parts(path)[2] not in self.formats:
                continue
            for rank, (source, index, layer, odf_rank) in enumerate(value["origins"]):
                fid = self.origin(source, index, path)
                self.db.execute("INSERT INTO mount VALUES(?,?,?,?,?,?,?)", (
                    self.current, path, rank, layer, fid, odf_rank, value["hidden_by"]))
        self.db.executemany("INSERT INTO asset VALUES(?,?)", assets)

    def scan(self, row):
        name, root, mod = row["name"], Path(row["root"]).expanduser().resolve(), row.get("mod")
        folder = mod_root(root, mod)
        group = row.get("group", "installation")
        print(f"Scanning {name}", file=sys.stderr, flush=True)
        self.current = self.db.execute("INSERT INTO site VALUES(NULL,?,?,?,?,?,NULL,NULL,NULL)",
                                       (name, str(root), mod, group, row.get("note"))).lastrowid
        collected = False
        if group != "physical":
            try:
                with stream(self.inspector.reader, "--mount", root, mod or "", *self.modules) as (meta, channel):
                    profile = meta["profile"].lower()
                    if self.profiles and profile not in self.profiles:
                        self.db.execute("DELETE FROM site WHERE id=?", (self.current,))
                        return
                    self.db.execute("UPDATE site SET profile=?,metadata=? WHERE id=?",
                                    (profile, dump(meta), self.current))
                    self.physical(folder)
                    collected = True
                    self.mounted(channel)
            except NoInventory as ex:
                self.db.execute("UPDATE site SET error=?,profile=NULL WHERE id=?", (str(ex), self.current))
                self.db.execute("DELETE FROM mount WHERE site=?", (self.current,))
                self.db.execute("DELETE FROM asset WHERE site=?", (self.current,))
                print(f"  Mount failed. {ex}", file=sys.stderr)
        if self.profiles and not self.db.execute("SELECT profile FROM site WHERE id=?", (self.current,)).fetchone()[0]:
            self.db.execute("DELETE FROM site WHERE id=?", (self.current,))
            return
        self.engines(root)
        if not collected:
            self.physical(folder)

    def finish(self):
        self.db.executescript(INDEXES.replace("CREATE INDEX ", "CREATE INDEX IF NOT EXISTS "))
        self.db.execute("ANALYZE")
        self.db.commit()
