"""Resolve references within one mount. Never search a host outside its VFS."""

from collections import Counter
from posixpath import basename, dirname, join, normpath


def stem(path):
    return basename(path).removesuffix(".odf")


class Lookup:
    """Keep only one site's asset names in memory at a time."""

    def __init__(self, db, site):
        self.paths, self.unique = set(), {}
        self.odf_assets = {}
        for (path,) in db.execute("SELECT path FROM asset WHERE site=?", (site,)):
            self.paths.add(path)
            leaf = basename(path)
            self.unique[leaf] = None if leaf in self.unique else path
        self.odf = {(stem(path), version) for path, version in db.execute(
            "SELECT path,odf_rank FROM mount WHERE site=? AND odf_rank IS NOT NULL", (site,))}
        self.lower = {row[0] for row in db.execute("SELECT path FROM mount WHERE site=? AND rank=1", (site,))}
        self.symbols = {row[0] for row in db.execute("""
            SELECT DISTINCT lower(o.spelling) FROM effective e
            JOIN observation o ON o.document=e.document JOIN feature f ON f.id=o.feature
            WHERE e.site=? AND e.ext='h' AND f.kind IN ('define','declaration','key')""", (site,))}
        self.named = {(row[0], row[1]) for row in db.execute("""
            SELECT DISTINCT r.kind,lower(r.target) FROM effective e
            JOIN reference r ON r.document=e.document
            WHERE e.site=? AND e.ext='spr' AND r.kind LIKE 'defines %'""", (site,))}

    def resolve(self, source, kind, target):
        # Large damage tables repeat the same asset names across weapons.
        # Cache only source-independent lookups. Includes depend on the
        # source and on the next version in this particular mount.
        if kind == "asset" and target in self.odf_assets:
            return self.odf_assets[target]
        key = target.replace("\\", "/").lower().strip()
        if kind in ("symbol", "alias"):
            return "symbol candidate" if key in self.symbols else "unknown symbol"
        if kind in ("sprite", "animation"):
            return f"{kind} candidate" if ("defines " + kind, key) in self.named else f"unresolved {kind}"
        if kind.startswith("defines ") or kind in ("parent", "identifier", "input"):
            return "unassessed"
        if kind == "odf" or key.endswith((".odf", ".list")) or (
            kind == "include" and source.endswith((".odf", ".list"))
        ):
            layer = int(kind == "include" and stem(key) == stem(source))
            if (stem(key), layer) in self.odf:
                result = "lower ODF" if layer else "ODF index"
            else:
                result = "missing lower ODF" if layer else "unresolved ODF"
            if kind == "asset" and len(self.odf_assets) < 16384:
                self.odf_assets[target] = result
            return result
        if kind == "include" and key in (source, basename(source)):
            return "lower path candidate" if source in self.lower else "missing lower path"
        if kind == "module":
            key = key.replace(".", "/") + ".lua"
        names = [key]
        if kind == "model" and not key.endswith(".sod"):
            names.append(key + ".sod")
        if kind == "texture" and not key.endswith((".dds", ".tga", ".bmp", ".png")):
            names = [key + ext for ext in (".tga", ".dds", ".bmp", ".png")]
        for name in names:
            if name in self.paths:
                return "path"
            if normpath(join(dirname(source), name)) in self.paths:
                return "relative candidate"
        found = [self.unique[basename(k)] for k in names if basename(k) in self.unique]
        if not found:
            return "unresolved path"
        if len(found) == 1 and found[0] is not None:
            return "name candidate"
        return "ambiguous name"


def link(db):
    db.executescript("""
        DROP TABLE IF EXISTS unresolved;
        DROP TABLE IF EXISTS link_count;
        CREATE TABLE unresolved(site INTEGER, file INTEGER, ref INTEGER, reason TEXT);
        CREATE TABLE link_count(site INTEGER, kind TEXT, result TEXT, occurrences INTEGER);
    """)
    for (site,) in db.execute("SELECT id FROM site WHERE profile IS NOT NULL"):
        lookup = Lookup(db, site)
        totals = Counter()
        batch = []
        for file, path, ref, kind, target, n in db.execute("""
            SELECT e.file,e.path,r.rowid,r.kind,r.target,r.occurrences FROM effective e
            JOIN reference r ON r.document=e.document WHERE e.site=?""", (site,)):
            result = lookup.resolve(path, kind, target)
            totals[kind, result] += n
            if result.startswith(("unresolved", "ambiguous", "missing", "unknown")):
                batch.append((site, file, ref, result))
                if len(batch) >= 2048:
                    db.executemany("INSERT INTO unresolved VALUES(?,?,?,?)", batch)
                    batch.clear()
        db.executemany("INSERT INTO unresolved VALUES(?,?,?,?)", batch)
        db.executemany("INSERT INTO link_count VALUES(?,?,?,?)", (
            (site, kind, result, n) for (kind, result), n in totals.items()))
    db.commit()
