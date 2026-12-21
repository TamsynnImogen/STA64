"""Join the existing canonical records. A literal match supplies a lead only."""

import csv
import re
import tomllib
from collections import defaultdict
from pathlib import Path

from odf_data import CFG_DIR, ODF_DIR, norm_key

from .reader import ROOT, dump

GAMES = {"sta1classic": "A1", "sta2classic": "A2", "fo3": "FO3", "fleetops4": "FO4", "fo4": "Roots"}
UNKNOWN = "Insufficient evidence"
VERIFIED = "Fully implemented and verified"
APPLIED = "Implemented but awaiting manual verification"
PARTIAL = "Partially implemented"
PARSED = "Parsed but not consumed"
MISSING = "Missing implementation"
INCORRECT = "Incorrect implementation"
NATIVE = "Equivalent native implementation"
IGNORED = "Intentionally ignored by the original engine"
UNSUPPORTED = "Unsupported by the original profile"
INVALID = "Invalid legacy content"
STATES = [VERIFIED, APPLIED, PARTIAL, PARSED, INCORRECT, MISSING, NATIVE, IGNORED, UNSUPPORTED, INVALID, UNKNOWN]
APPLIES = {VERIFIED, APPLIED, NATIVE}
ISSUES = {
    "dsl": "#2436", "drl": "#2436", "aip": "#2361", "cfg": "#2224",
    "ini": "#2276", "lua": "#2355", "h": "#2099", "tt": "#2356",
    "prf": "#2440", "dat": "#2439", "set": "#2439",
}


def read_csv(path):
    with path.open(encoding="utf-8-sig", newline="") as f:
        yield from csv.DictReader(f)


def record_status(record, profile):
    game = GAMES.get(profile)
    if game is None:
        return UNKNOWN, ""
    support = record.get("support", record)
    evidence = support.get("verified", {}).get(game, "")
    if game in support.get("ignored", ()):
        return IGNORED, evidence
    status = support.get("status")
    if isinstance(status, dict):
        status = status.get(game)
    # An original-engine bench grade is not a matched STA64 regression check.
    return {"yes": APPLIED, "partial": PARTIAL, "parsed": PARSED, "no": MISSING}.get(status, UNKNOWN), evidence


def matrix_key(ext, kind, family):
    if kind in ("variable", "define", "declaration", "key", "reader-only key"):
        kind = "record"
    if kind == "record":
        family = norm_key(family)
    if ext != "xml":
        family = family.lower()
    return ext, kind, family


def documents():
    for folder in (ODF_DIR, CFG_DIR):
        for path in sorted(folder.rglob("*.toml")):
            with path.open("rb") as f:
                record = tomllib.load(f)
            if folder == ODF_DIR:
                key = "odf", norm_key(record["key"])
            else:
                key = record["file"].lower(), record["entry"].lower()
            yield key, (str(path.relative_to(ROOT)), record)


def rust_leads(keys):
    # Search for exact literals, labelling tests separately. Never import a support
    # grade, original behaviour or an absence finding from this string search.
    by_name = defaultdict(list)
    tests = defaultdict(list)
    literal = re.compile(r'"([#@a-zA-Z_][a-zA-Z0-9_#@.:/-]{1,110})"')
    for path in sorted((ROOT / "crates").glob("*/**/*.rs")):
        rel = path.relative_to(ROOT)
        if any(p in rel.parts for p in ("target", "examples", "benches")):
            continue
        test = "tests" in rel.parts or rel.stem in ("tests", "test")
        for n, line in enumerate(path.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if "#[cfg(test)]" in line or "#[test]" in line:
                test = True
            if '"' not in line or line.lstrip().startswith("//"):
                continue
            for value in literal.findall(line):
                key = value.lower()
                if key in keys:
                    matches = (tests if test else by_name)[key]
                    if len(matches) < 5:
                        matches.append(f"{rel}:{n}")
    return by_name, tests


class Evidence:
    def __init__(self, args, keys):
        self.keys = keys
        self.records = dict(documents())
        self.previous, self.guide, self.sections = {}, defaultdict(list), {}
        self.pages = defaultdict(list)
        self.reviewed = {}
        for path in args.evidence:
            for row in read_csv(path):
                if "Identifier" in row and "Runtime status" in row:
                    self.previous[matrix_key(row["Format"], row["Kind"], row["Identifier"])] = row
                elif "PDF page" in row:
                    self.sections[int(row["PDF page"])] = row["Section"]
                elif "Command" in row and "File" in row:
                    self.guide[row["File"]].append((row["Command"], row["Context"], row["Page"]))
                elif "profile" in row and "family" in row:
                    key = tuple(row[k] for k in ("ext", "schema", "kind", "family", "profile"))
                    if key in self.reviewed or row["status"] not in STATES:
                        raise ValueError(f"duplicate or invalid evidence {key}")
                    if row["status"] == VERIFIED and not all(row.get(k) for k in ("original", "runtime", "tests")):
                        raise ValueError(f"verification requires matched evidence for {key}")
                    self.reviewed[key] = row
                else:
                    raise ValueError(f"unknown evidence columns in {path}")
        if args.guide_text:
            for page, text in enumerate(args.guide_text.read_text(encoding="utf-8").split("\f"), 1):
                for word in set(re.findall(r"[a-z_][a-z_0-9]{2,}", text.lower())) & keys:
                    self.pages[word].append(page)
        self.extensions = defaultdict(list)
        matrix = {row["ID"]: row for row in read_csv(ROOT / "docs/A2FO_GUIDE.csv")}
        for row in read_csv(ROOT / "docs/A2FO_FIELDS.csv"):
            key = row["Field or related identifier"].lower()
            matches = [matrix[i] for i in row["Matrix IDs"].split() if i in matrix]
            self.extensions[key].append({
                "module": row["Module"], "source": row["Source occurrence"],
                "matrix": row["Matrix IDs"], "issues": sorted({v["Issue"] for v in matches}),
                "pages": sorted({v["PDF pages"] for v in matches}),
            })
        self.source, self.tests = rust_leads(keys)

    def lookup(self, ext, schema, kind, family, profile):
        name = family.lower()
        record_key = None
        if ext == "odf" and schema == "odf" and kind in ("key", "class"):
            record_key = "odf", norm_key(("classlabel=" if kind == "class" else "") + family)
        elif ext in ("h", "cfg") and kind in ("key", "define", "declaration"):
            record_key = schema, name
        record_path, record = self.records.get(record_key, ("", {}))
        status, original = record_status(record, profile)
        manual = record.get("manual", {})
        prior = self.previous.get(matrix_key(ext, kind, family), {})
        guide = self.guide.get(record_path, ()) if record_path else ()
        terms = [name, name.rsplit("@", 1)[-1].rsplit("/", 1)[-1]]
        words = list(dict.fromkeys(terms))
        pages = sorted({p for k in words for p in self.pages.get(k, ())})
        extensions = [entry for k in words for entry in self.extensions.get(k, ())]
        result = {
            "status": status, "record": record_path, "original": original,
            "type": manual.get("kind", ""), "effect": manual.get("purpose", ""),
            "limits": record.get("support", record).get("note", ""),
            "guide_index": guide, "page_leads": pages,
            "sections": sorted({self.sections[p] for p in pages if self.sections.get(p)}),
            "a2fo_leads": extensions, "prior": {k: prior[k] for k in (
                "Runtime status", "Tracker", "Reader family", "Consumer to check", "Test family",
                "Index pages", "Body page leads", "Runtime proof",
            ) if prior.get(k)},
            "rust_leads": [v for k in words for v in self.source.get(k, ())],
            "test_leads": [v for k in words for v in self.tests.get(k, ())],
            "issue": prior.get("Tracker") or {
                "gamekey.map": "#2002", "input.map": "#960", "xml/FoSettings": "#2440",
            }.get(schema, ISSUES.get(ext, "#2355")),
            "runtime": "", "tests": "", "defaults": "", "units": "", "dependencies": "",
        }
        specific = self.reviewed.get((ext, schema, kind, family, profile), {})
        for key in ("status", "original", "effect", "runtime", "tests", "issue", "type",
                    "defaults", "units", "limits", "dependencies", "guide_index"):
            if specific.get(key):
                result[key] = specific[key]
        return result


def annotate(args, db):
    db.execute("DROP TABLE IF EXISTS assessment")
    db.execute("""CREATE TABLE assessment(
        feature INTEGER, profile TEXT, status TEXT, record TEXT, original TEXT, issue TEXT,
        detail TEXT, PRIMARY KEY(feature,profile)) WITHOUT ROWID""")
    keys = {row[0].lower() for row in db.execute("SELECT DISTINCT family FROM feature")}
    keys |= {k.rsplit("@", 1)[-1].rsplit("/", 1)[-1] for k in keys}
    evidence = Evidence(args, keys)
    for key, profile, ext, schema, kind, family in db.execute("""
        SELECT DISTINCT u.feature,u.profile,f.ext,f.schema,f.kind,f.family
        FROM usage u JOIN feature f ON f.id=u.feature ORDER BY 1,2"""):
        row = evidence.lookup(ext, schema, kind, family, profile)
        db.execute("INSERT INTO assessment VALUES(?,?,?,?,?,?,?)", (
            key, profile, row["status"], row["record"], row["original"], row["issue"], dump(row)))
    db.commit()
