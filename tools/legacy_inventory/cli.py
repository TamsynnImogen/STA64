"""Subcommand for tools/data_inventory.py. Keep its original --game workflow intact."""

import argparse
import json
import os
import sqlite3
import subprocess
import sys
import hashlib
from contextlib import contextmanager
from pathlib import Path

from .extract import DEPENDENCIES, FORMATS
from .reader import ROOT, Inspector, digest, discover, dump
from .scan import Census


def routes(args):
    for root in args.install:
        yield {"name": root.name + (f" / {args.mod}" if args.mod else ""), "root": str(root), "mod": args.mod}
    for root in args.discover:
        yield from discover(root.expanduser().resolve())
    for manifest in args.manifest:
        yield from json.loads(manifest.read_text(encoding="utf-8"))


def generate(args, db, rows):
    with Inspector(args.reader, args.cache or args.out / "cache.sqlite") as inspector:
        db.execute("PRAGMA synchronous=NORMAL")
        db.execute("PRAGMA cache_size=-49152")
        db.execute("PRAGMA temp_store=FILE")
        identity = dump([rows, args.format, args.profile, inspector.version,
                         digest(Path(__file__)), digest(Path(__file__).with_name("scan.py"))])
        signature = hashlib.sha256(identity.encode()).hexdigest()
        prior = db.execute("SELECT name FROM sqlite_master WHERE name='progress'").fetchone()
        if prior:
            sig, completed, revision, inspector.hits, inspector.misses = db.execute("SELECT * FROM progress").fetchone()
            if sig != signature:
                raise ValueError("different inputs or reader, use a fresh scan directory")
        else:
            completed = 0
            rev = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True)
            revision = rev.stdout.strip() or "unknown"
        scan = Census(db, inspector, set(args.format or FORMATS + DEPENDENCIES), set(args.profile), bool(prior))
        if not prior:
            db.execute("CREATE TABLE progress(signature,completed,revision,reused,inspected)")
            db.execute("INSERT INTO progress VALUES(?,0,?,0,0)", (signature, revision))
            db.commit()
        for number, row in enumerate(rows[completed:], completed + 1):
            scan.scan(row)
            db.execute("UPDATE progress SET completed=?,reused=?,inspected=?",
                       (number, inspector.hits, inspector.misses))
            db.commit()
        scan.finish()
        db.execute("CREATE TABLE IF NOT EXISTS run(revision TEXT, readers TEXT, reused INTEGER, inspected INTEGER)")
        db.execute("CREATE TABLE IF NOT EXISTS filters(value TEXT)")
        db.execute("DELETE FROM filters")
        db.execute("INSERT INTO filters VALUES(?)", (dump({
            "format": sorted(set(args.format)), "profile": sorted(set(args.profile)),
        }),))
        db.execute("DELETE FROM run")
        db.execute("INSERT INTO run VALUES (?,?,?,?)", (
            revision, inspector.version, inspector.hits, inspector.misses))
        print(f"Reused {inspector.hits} documents and inspected {inspector.misses}", file=sys.stderr)
        if not db.execute("SELECT 1 FROM site").fetchone():
            raise ValueError("no matching profiles")
        db.commit()


@contextmanager
def staging(args):
    if args.resume:
        yield args.out / "inventory.partial.sqlite"
    else:
        import tempfile
        with tempfile.TemporaryDirectory(dir=args.out) as work:
            yield Path(work) / "scan"


def main(argv):
    parser = argparse.ArgumentParser(description="Inventory physical, visible and selected legacy content. "
                                      "Keep the output and cache outside the repository and game directories.")
    parser.add_argument("--install", action="append", type=Path, default=[], help="one installation root or Data")
    parser.add_argument("--mod", help="mod folder under the selected installation")
    parser.add_argument("--discover", action="append", type=Path, default=[], help="find installations below this directory")
    parser.add_argument("--manifest", action="append", type=Path, default=[], help="JSON array of name, root, optional mod/group/note")
    parser.add_argument("--reader", type=Path, default=ROOT / "target/debug/examples/legacy_formats")
    parser.add_argument("--format", type=lambda s: s.lower().lstrip("."), action="append", default=[],
                        choices=FORMATS + DEPENDENCIES, help="limit scanned extensions, repeatable")
    parser.add_argument("--profile", type=str.lower, action="append", default=[], help="select a detected engine profile")
    parser.add_argument("--out", type=Path, required=True, help="private report directory")
    parser.add_argument("--cache", type=Path, help="share a local probe cache between reports")
    parser.add_argument("--report-only", action="store_true", help="query a completed scan without reading installations")
    parser.add_argument("--resume", action="store_true",
                        help="retain or resume an interrupted scan of unchanged installations")
    parser.add_argument("--scan-only", action="store_true", help="write the private database without reports")
    parser.add_argument("--guide-text", type=Path, help="local PDF text with form feeds between pages")
    parser.add_argument("--evidence", action="append", type=Path, default=[], help="join earlier compatibility reviews")
    parser.add_argument("--list", choices=["unknown", "unconsumed", "unresolved", "missing", "incorrect", "diagnostics"])
    parser.add_argument("--compare-profiles", action="store_true")
    parser.add_argument("--compare-commits", type=Path, help="earlier report directory")
    args = parser.parse_args(argv)
    if args.scan_only and (args.report_only or args.list or args.compare_profiles or args.compare_commits):
        parser.error("--scan-only excludes report and list options")
    if args.mod and len(args.install) != 1:
        parser.error("--mod needs exactly one --install")
    db_path = args.out / "inventory.sqlite"
    if not args.report_only:
        rows = list(routes(args))
        if not rows:
            parser.error("supply --install, --manifest or --discover with at least one route")
        if len({r["name"] for r in rows}) != len(rows):
            parser.error("duplicate installation names, use a manifest with distinct names")
        for row in rows:
            path = Path(row["root"]).expanduser().resolve()
            if any(p and (p.resolve() == path or path in p.resolve().parents) for p in (args.out, args.cache)):
                parser.error(f"report or cache inside installation {path}")
        args.out.mkdir(mode=0o700, parents=True, exist_ok=True)
        with staging(args) as work:
            db = sqlite3.connect(work)
            try:
                generate(args, db, rows)
            finally:
                db.close()
            os.replace(work, db_path)
    if not db_path.is_file():
        parser.error("no existing inventory.sqlite")
    if not args.scan_only:
        from .report import reports
        db = sqlite3.connect(db_path)
        try:
            if args.report_only and not args.list:
                filters = json.loads(db.execute("SELECT value FROM filters").fetchone()[0])
                for field, values in filters.items():
                    supplied = getattr(args, field)
                    if supplied and sorted(set(supplied)) != values:
                        parser.error(f"cannot change scanned {field} filter without rescanning or --list")
                    setattr(args, field, values)
            reports(args, db)
        finally:
            db.close()
