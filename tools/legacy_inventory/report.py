"""Project the private database to per-site, per-profile and per-revision reports."""

import csv
import json
import sys
from itertools import groupby
from collections import Counter, defaultdict

from .evidence import (
    APPLIES, INCORRECT, MISSING, PARSED, PARTIAL, UNKNOWN, VERIFIED, annotate,
)
from .extract import FORMATS, DEPENDENCIES
from .links import link
from .reader import dump

FORMATS_ALL = FORMATS + DEPENDENCIES
STATUS_FILTERS = {"missing": MISSING, "incorrect": INCORRECT, "unconsumed": PARSED, "unknown": UNKNOWN}
QUERY = """SELECT s.name AS installation,u.profile,f.ext,f.schema,f.kind,f.family,u.occurrences,
    u.files,a.status,a.issue,a.record,u.example FROM usage u
    JOIN site s ON s.id=u.site JOIN feature f ON f.id=u.feature
    JOIN assessment a ON a.profile=u.profile AND a.feature=u.feature"""
LISTS = {
    "unresolved": """SELECT s.name AS installation,s.profile AS profile,x.ext AS ext,x.path,x.member,
        r.kind,r.target,r.locations,r.occurrences,u.reason FROM unresolved u JOIN site s ON s.id=u.site
        JOIN file x ON x.id=u.file JOIN reference r ON r.rowid=u.ref""",
    "diagnostics": """SELECT s.name AS installation,s.profile AS profile,x.ext AS ext,x.path,x.member,
        d.message,d.locations FROM diagnostic d JOIN file x ON x.document=d.document
        JOIN physical p ON p.file=x.id JOIN site s ON s.id=p.site
        UNION ALL SELECT s.name,s.profile,'' AS ext,p.path,'',p.message,'' FROM problem p JOIN site s ON s.id=p.site""",
}


def present(db, table):
    return db.execute("SELECT 1 FROM sqlite_master WHERE name=?", (table,)).fetchone() is not None


def usage(db):
    db.executescript("""
        DROP TABLE IF EXISTS usage;
        DROP TABLE IF EXISTS feature_count;
        CREATE TABLE feature_count(
            document INTEGER, feature INTEGER, occurrences INTEGER, first_line INTEGER,
            PRIMARY KEY(document,feature)
        ) WITHOUT ROWID;
        INSERT INTO feature_count
            SELECT document,feature,sum(occurrences),
                min(CAST(substr(locations,1,instr(locations || ',', ',')-1) AS INTEGER))
            FROM observation GROUP BY document,feature;
        CREATE TABLE usage(site INTEGER, profile TEXT, feature INTEGER, occurrences INTEGER,
            files INTEGER, example TEXT, PRIMARY KEY(site,feature)) WITHOUT ROWID;
    """)
    for site, profile in db.execute("SELECT id,profile FROM site WHERE profile IS NOT NULL"):
        # Multiple files can have the same bytes, and an observation can span several
        # lines. Count the files once per feature and retain all occurrence weights.
        db.execute("""INSERT INTO usage
            WITH docs AS MATERIALIZED (
                SELECT document, count(*) AS copies, min(path) AS path
                FROM effective WHERE site=? AND document IS NOT NULL GROUP BY document
            )
            SELECT ?,?,o.feature,sum(o.occurrences*d.copies),sum(d.copies),
                min(d.path || ':' || o.first_line)
            FROM docs d CROSS JOIN feature_count o ON o.document=d.document
            GROUP BY o.feature""", (site, site, profile))
    db.execute("CREATE INDEX IF NOT EXISTS usage_by_feature ON usage(feature,profile)")
    db.commit()


def write_csv(path, columns, rows):
    with path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        writer.writerow(columns)
        writer.writerows(rows)


def export(db, out, name, query, params=()):
    data = db.execute(query, params)
    write_csv(out / (name + ".csv"), [v[0] for v in data.description], data)


def listing(db, args):
    query = LISTS.get(args.list, QUERY)
    filters, params = [], []
    if args.list in STATUS_FILTERS:
        filters.append("status=?")
        params.append(STATUS_FILTERS[args.list])
    for col, values in (("ext", args.format), ("profile", args.profile)):
        if values:
            filters.append(col + " IN (" + ",".join("?" for _ in values) + ")")
            params.extend(values)
    suffix = " WHERE " + " AND ".join(filters) if filters else ""
    rows = db.execute("SELECT * FROM (" + query + ")" + suffix, params)
    writer = csv.writer(sys.stdout)
    writer.writerow([col[0] for col in rows.description])
    writer.writerows(rows)


def totals(db):
    info = {key: defaultdict(Counter) for key in [None] + [r[0] for r in db.execute("SELECT id FROM site")]}
    for site, ext, files, packed, good in db.execute("""
        SELECT p.site,f.ext,count(*),sum(f.entry>=0),count(f.document) FROM physical p
        JOIN file f ON f.id=p.file GROUP BY 1,2 UNION ALL
        SELECT NULL,ext,count(*),sum(entry>=0),count(document) FROM file GROUP BY ext"""):
        info[site][ext].update(physical=files, packed=packed, read=good)
    for key, relation, predicate in (("visible", "visible", "1"), ("lower", "mount", "m.rank>0"),
                                     ("selected", "effective", "1")):
        for site, ext, count in db.execute(f"""SELECT m.site,f.ext,count(*) FROM {relation} m
            JOIN file f ON m.file=f.id WHERE {predicate} GROUP BY 1,2"""):
            info[site][ext][key] = count
            info[None][ext][key] += count
    for site, ext, parsed, nonempty, warned, failed in db.execute("""
        SELECT e.site,e.ext,count(d.records),sum(coalesce(d.records,0)>0),
            sum(coalesce(d.warnings,0)>0),sum(d.error IS NOT NULL OR e.document IS NULL)
        FROM effective e LEFT JOIN document d ON d.id=e.document GROUP BY 1,2"""):
        for where in (site, None):
            info[where][ext].update(parsed=parsed, nonempty=nonempty, warned=warned, failed=failed)
    for site, ext, status, count in db.execute("""
        SELECT u.site,f.ext,a.status,count(*) FROM usage u JOIN feature f ON f.id=u.feature
        JOIN assessment a ON a.profile=u.profile AND a.feature=u.feature GROUP BY 1,2,3
        UNION ALL
        SELECT NULL,f.ext,a.status,count(*) FROM assessment a JOIN feature f ON f.id=a.feature
        GROUP BY 2,3"""):
        row = info[site][ext]
        row["rules"] += count
        row[status] += count
        if status in APPLIES:
            row["implemented"] += count
        if status == VERIFIED:
            row["verified"] += count
    for ext, observed, selected in db.execute("""
        SELECT ext,count(*),sum(EXISTS(SELECT 1 FROM usage WHERE feature=f.id)) FROM feature f GROUP BY ext"""):
        info[None][ext].update(unique_observed=observed, unique_selected=selected)
    return info


def ratio(n, total):
    return f"{n}/{total} ({100*n/total:.1f}%)" if total else "—"


def coverage(data, formats):
    lines = [
        "| Format | Physical | Packed | Visible | Lower paths | Selected | Reader | Runtime | Verified |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for ext in formats:
        row = data[ext]
        values = [ext.upper()] + [str(row[k]) for k in ("physical", "packed", "visible", "lower", "selected")]
        values.extend((ratio(row["parsed"], row["selected"]), ratio(row["implemented"], row["rules"]),
                       ratio(row["verified"], row["rules"])))
        lines.append("| " + " | ".join(values) + " |")
    return lines


def site_report(db, out, site, data, formats):
    sid, name, root, mod, category, note, profile, raw, error = site
    meta = json.loads(raw or "{}")
    lines = [f"# {name}", "", f"Source group is {category}. {note or ''}", "", f"Root is {root}.",
             f"Selected mod is {mod or 'base'}. Detected profile is {profile or 'unavailable'}.", ""]
    if error:
        lines += [f"Mount failed. {error}", ""]
    if meta:
        lines.append(f"Detection used {meta['detection']}. {meta['detail']}")
        if meta.get("packages_version"):
            lines.append(f"Package version is {meta['packages_version']}.")
        for i, layer in enumerate(meta["layers"]):
            lines.append(f"- Layer {i} {layer['name']} at {layer['root']} with {len(layer['archives'])} archives")
        for record in meta["info"]:
            properties = [f"{key}={v}" for key, v in record.items() if key not in ("modules", "layer")]
            lines.append(f"- Layer {record['layer']} " + ", ".join(properties))
        lines.append("- Selected modules among the tested names " + (", ".join(meta["selected_modules"]) or "none"))
        lines.extend(f"- {warning}" for warning in meta["warnings"])
        lines.append("")
    for path, sha, version in db.execute("SELECT path,sha256,file_version FROM engine WHERE site=?", (sid,)):
        lines.append(f"- Host candidate {path}, version {version or 'unavailable'}, SHA-256 {sha}")
    lines += ["", "## Coverage", "", *coverage(data, formats), "",
              "See the main report for denominators. Physical files can be shared with other routes.", ""]
    if profile:
        lines += ["## Outstanding reviews", ""]
        for state in (INCORRECT, MISSING, PARSED, PARTIAL, UNKNOWN):
            rows = db.execute(QUERY + " WHERE u.site=? AND a.status=? ORDER BY u.files DESC, f.ext, f.family LIMIT 15",
                              (sid, state))
            count = sum(v[state] for v in data.values())
            lines += [f"### {state} ({count})", ""]
            for row in rows:
                lines.append(f"- {row[2]} {row[3]} {row[4]} {row[5]} in {row[7]} files, e.g. {row[11]} ({row[9]})")
            lines.append("")
        lines += ["Full list in [usage.csv](../usage.csv). Only an implementation review can establish necessity.", ""]
    path = f"sites/{sid:03}.md"
    (out / path).write_text("\n".join(lines), encoding="utf-8")
    return path


def summaries(args, db):
    info = totals(db)
    revision, readers, hits, misses = db.execute("SELECT * FROM run").fetchone()
    formats = [ext for ext in FORMATS_ALL if not args.format or ext in args.format]
    lines = ["# Local legacy inventory", "", f"STA64 revision {revision}.",
             f"Reused {hits} probes and inspected {misses} distinct document contexts.", "",
             "Physical totals deduplicate absolute paths and archive indexes. Visible paths and "
             "readers count each mount separately. Lower paths are the lower VFS versions, not all masked files. "
             "Selected counts use first paths, ODF index winners and the root events fallback. "
             "These are candidates. Execution, includes, and special loaders need separate checks.", "",
             "Reader counts require a native reader returning a record count, including zero. Warnings and empty "
             "results are separate in summary.json. Runtime counts existing applied grades or a reviewed equivalent. "
             "Verified counts require explicit matched evidence. Both use distinct feature and detected profile pairs. "
             "Unknown, inapplicable and ignored entries are in the denominator. A dash means there was no denominator.", "",
             *coverage(info[None], formats), "", "## Installations and fragments", ""]
    out = args.out
    (out / "sites").mkdir(exist_ok=True)
    summary = {"revision": revision, "readers": readers, "reused": hits, "inspected": misses,
               "formats": info[None], "sites": [], "filters": {"format": sorted(set(args.format)), "profile": sorted(set(args.profile))}}
    for row in db.execute("SELECT * FROM site ORDER BY id"):
        sid, name, root, mod, category, note, profile, meta, error = row
        path = site_report(db, out, row, info[sid], formats)
        lines.append(f"- [{name}]({path}) — {profile or ('mount failed' if error else 'physical only')}")
        summary["sites"].append({"id": sid, "name": name, "root": root, "mod": mod, "group": category,
                                 "note": note, "profile": profile, "mount": json.loads(meta or "null"),
                                 "error": error, "formats": info[sid], "report": path})
    (out / "summary.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    (out / "report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return summary


def compare(args, db, summary):
    if args.compare_profiles:
        export(db, args.out, "profiles", """
            SELECT f.ext,f.schema,f.kind,f.family,u.profile,a.status,count(*) AS sites,
                   sum(u.occurrences) AS occurrences,sum(u.files) AS files
            FROM usage u JOIN feature f ON f.id=u.feature
            JOIN assessment a ON a.profile=u.profile AND a.feature=u.feature
            GROUP BY u.feature,u.profile ORDER BY 1,2,3,4,5""")
    if args.compare_commits:
        prior = json.loads((args.compare_commits / "summary.json").read_text(encoding="utf-8"))
        prior_filters = {k: sorted(set(v or [])) for k, v in prior.get("filters", {}).items()}
        if prior_filters != summary["filters"]:
            raise ValueError("revision comparison requires the same filters")
        def identities(s):
            return {(row["name"], row["root"], row["mod"]) for row in s["sites"]}
        if identities(prior) != identities(summary):
            raise ValueError("revision comparison requires the same installations")
        rows = []
        for ext in FORMATS_ALL:
            left, right = prior["formats"].get(ext, {}), summary["formats"].get(ext, {})
            for k in sorted(set(left) | set(right)):
                old, new = left.get(k, 0), right.get(k, 0)
                rows.append((prior["revision"], summary["revision"], ext, k, old, new, new - old))
        write_csv(args.out / "changes.csv", ["before", "after", "ext", "metric", "old", "new", "delta"], rows)
        write_csv(args.out / "feature_changes.csv",
                  ["ext", "schema", "kind", "family", "profile", "old_status", "new_status",
                   "old_occurrences", "new_occurrences"], changes(args.compare_commits, args.out))


def changes(previous, current):
    """Merge sorted feature reports without loading the full corpus."""
    def read(path):
        with (path / "features.csv").open(newline="", encoding="utf-8") as stream:
            for row in csv.DictReader(stream):
                key = tuple(row[k] for k in ("ext", "schema", "kind", "family", "profile"))
                yield key, row["status"], row["occurrences"]

    old, new = read(previous), read(current)
    before, after = next(old, None), next(new, None)
    while before or after:
        if not after or (before and before[0] < after[0]):
            yield (*before[0], before[1], "", before[2], "0")
            before = next(old, None)
        elif not before or after[0] < before[0]:
            yield (*after[0], "", after[1], "0", after[2])
            after = next(new, None)
        else:
            if before[1:] != after[1:]:
                yield (*after[0], before[1], after[1], before[2], after[2])
            before, after = next(old, None), next(new, None)


def feature_csv(db, out):
    columns = ["ext", "schema", "kind", "family", "profile", "occurrences", "sites", "example",
               "reader", "status", "record", "original", "type", "defaults", "units", "limits",
               "dependencies", "effect", "runtime", "tests", "guide_index", "page_leads", "sections",
               "a2fo_leads", "rust_leads", "test_leads", "prior", "issue"]
    def rows():
        readers = defaultdict(set)
        for ext, schema, reader in db.execute("SELECT DISTINCT ext,schema,reader FROM document WHERE reader IS NOT NULL"):
            readers[ext, schema].add(reader)
        for row in db.execute("""SELECT f.ext,f.schema,f.kind,f.family,u.profile,sum(u.occurrences),
            count(*),min(u.example),a.detail FROM usage u JOIN feature f ON f.id=u.feature
            JOIN assessment a ON a.profile=u.profile AND a.feature=u.feature
            GROUP BY u.feature,u.profile ORDER BY 1,2,3,4,5"""):
            detail = json.loads(row[-1])
            values = [detail.get(key) for key in columns[9:]]
            yield (*row[:-1], " | ".join(sorted(readers[row[:2]])),
                   *(val if isinstance(val, str) else dump(val) for val in values))
    write_csv(out / "features.csv", columns, rows())


def index_ranges(db):
    # One family at a time. Keep exact tuples in indices.csv for combinations
    # and gaps which a minimum/maximum pair cannot describe.
    rows = db.execute("""SELECT DISTINCT f.id,f.ext,f.schema,f.kind,f.family,o.indices
        FROM feature f JOIN observation o ON f.id=o.feature
        WHERE o.indices IS NOT NULL ORDER BY f.id,o.indices""")
    for _, family in groupby(rows, key=lambda row: row[0]):
        observed = defaultdict(set)
        for _, ext, schema, kind, name, indices in family:
            for position, digits in enumerate(indices.split(","), 1):
                observed[position].add(int(digits))
        for position, values in sorted(observed.items()):
            yield ext, schema, kind, name, position, min(values), max(values), len(values)


def reports(args, db):
    db.execute("PRAGMA cache_size=-49152")
    db.execute("PRAGMA temp_store=FILE")
    if not present(db, "usage_by_feature") or not present(db, "feature_count"):
        print("Aggregating observations", file=sys.stderr, flush=True)
        usage(db)
    if args.evidence or args.guide_text or not present(db, "assessment_ready"):
        print("Joining reviewed records and source leads", file=sys.stderr, flush=True)
        annotate(args, db)
        db.execute("CREATE INDEX IF NOT EXISTS assessment_ready ON assessment(status)")
    if not present(db, "link_results"):
        print("Checking references within mounted content", file=sys.stderr, flush=True)
        link(db)
        db.execute("CREATE INDEX IF NOT EXISTS link_results ON unresolved(site)")
    if args.list:
        listing(db, args)
        return
    print("Writing reports", file=sys.stderr, flush=True)
    export(db, args.out, "usage", QUERY + " ORDER BY s.id,u.feature")
    export(db, args.out, "engines", """SELECT s.name,e.path,e.file_version,e.product_version,e.sha256
        FROM engine e JOIN site s ON s.id=e.site ORDER BY s.id,e.path""")
    export(db, args.out, "schemas", """SELECT d.ext,d.schema,d.encoding,d.reader,count(*) AS contexts,
        sum(d.records) AS records,sum(d.warnings) AS warnings,count(d.error) AS errors
        FROM document d GROUP BY 1,2,3,4 ORDER BY 1,2,3,4""")
    export(db, args.out, "physical_features", """WITH copies AS MATERIALIZED (
            SELECT document,min(id) AS sample,count(*) AS n FROM file WHERE document IS NOT NULL GROUP BY document
        ), measures AS (
            SELECT c.feature,sum(c.occurrences*p.n) AS occurrences, sum(p.n) AS files,
                min(p.sample) AS sample FROM copies p CROSS JOIN feature_count c ON c.document=p.document
            GROUP BY c.feature
        )
        SELECT f.ext,f.schema,f.kind,f.family,m.occurrences,m.files,x.path,x.entry,x.member,c.first_line,
            EXISTS(SELECT 1 FROM usage u WHERE u.feature=m.feature) AS selected_somewhere
        FROM measures m JOIN feature f ON f.id=m.feature JOIN file x ON x.id=m.sample
        JOIN feature_count c ON c.document=x.document AND c.feature=m.feature ORDER BY 1,2,3,4""")
    export(db, args.out, "containers", "SELECT * FROM container ORDER BY path")
    export(db, args.out, "indices", """SELECT f.ext,f.schema,f.kind,f.family,o.spelling,o.indices,
        sum(o.occurrences) AS distinct_document_occurrences FROM observation o
        JOIN feature f ON f.id=o.feature WHERE o.indices IS NOT NULL
        GROUP BY o.feature,o.spelling,o.indices ORDER BY 1,2,3,4,5""")
    write_csv(args.out / "ranges.csv",
              ["ext", "schema", "kind", "family", "position", "minimum", "maximum", "distinct"],
              index_ranges(db))
    feature_csv(db, args.out)
    summary = summaries(args, db)
    compare(args, db, summary)
    print(f"Report written to {args.out / 'report.md'}", file=sys.stderr)
