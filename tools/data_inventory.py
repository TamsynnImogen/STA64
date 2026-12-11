#!/usr/bin/env python3
"""Inventory every data feature STA64 must understand in Armada I, Armada II
and Fleet Operations: ODF keys and class labels, techtree (.tt / .xml) forms,
.cfg keys and .aip variables. Writes Markdown + CSV reports.

Each game is one or more roots (folders, searched recursively). Armada I's
`.zfs` archives found in a root are read too (repeating 4-byte XOR with the
header key). Fleet Operations' `ODF.fpq` must be extracted first:

    cargo run -p sta_fpq --release --example fpq -- <FO>/Data/ODF.fpq extract <dir>/odf

then pass <dir> as a second FO root. Earlier roots win when the same relative
path exists twice (so list the loose install first).

usage:
  data_inventory.py --out docs/data --repo . \
      --game "A1=<A1 install>" --game "A2=<A2 install>" \
      --game "FO=<FO>/Data,<fpq extract dir>"

The committed ODF reports record key names and presence only (no counts, no samples:
ADR 0003); the other reports (`--reports`) still carry counts and samples, do not commit them.
"""

import argparse
import csv
import re
import struct
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import odf_progress  # noqa: E402

HERE = Path(__file__).resolve().parent.parent / "docs" / "data"
STATUSES = ("yes", "partial", "parsed")
# Games of the `ignored` and `verified` columns of odf_support.csv: the Fleet Operations builds
# are told apart (FO3 = 3.x / Dominion War, FO4 = 4.0 / Evolution, Roots) because their engines
# differ.
IGNORED_GAMES = ("A1", "A2", "FO3", "FO4", "Roots")
FO_BUILDS = ("FO3", "FO4", "Roots")
TYPES = ("odf", "tt", "xml", "cfg", "aip")
DEFAULT_EXCLUDE = ("/mods/", "reshade-shaders", "_backup", "/backups/", "/save/")

# ---------------------------------------------------------------- sources


def read_zfs(path: Path):
    """Yield (name, bytes) from an Armada I ZFS archive."""
    b = path.read_bytes()
    magic, _ver, maxn, per, count, key, first = struct.unpack_from("<4s6I", b, 0)
    if magic != b"ZFSF":
        return
    k = struct.pack("<I", key)
    off, n = first, 0
    while off and n < count:
        (nxt,) = struct.unpack_from("<I", b, off)
        o = off + 4
        for _ in range(per):
            name = b[o : o + maxn].split(b"\0")[0].decode("latin1")
            fo, _idx, size, _t, flags = struct.unpack_from("<5I", b, o + maxn)
            o += maxn + 20
            if not name:
                continue
            n += 1
            data = b[fo : fo + size]
            if key:
                # Whole words are XOR'd with the key; the last size % 4 bytes are plain.
                whole = len(data) & ~3
                data = bytes(c ^ k[i & 3] for i, c in enumerate(data[:whole])) + data[whole:]
            if flags:
                print(f"warning: {path.name}:{name} compressed (flags {flags}), skipped", file=sys.stderr)
                continue
            yield name, data
        off = nxt


def collect(roots, exclude):
    """{type: {relpath_lower: (display_path, text)}} for one game."""
    files = {t: {} for t in TYPES}
    for root in roots:
        root = Path(root)
        for p in sorted(root.rglob("*")):
            if not p.is_file():
                continue
            rel = p.relative_to(root).as_posix()
            low = "/" + rel.lower()
            if any(x in low for x in exclude):
                continue
            ext = p.suffix.lower().lstrip(".")
            if ext == "zfs":
                for name, data in read_zfs(p):
                    e = name.rsplit(".", 1)[-1].lower()
                    if e in files:
                        key = f"{p.name}/{name}".lower()
                        files[e].setdefault(key, (f"{p.name}:{name}", data.decode("latin1")))
            elif ext in files:
                files[ext].setdefault(rel.lower(), (rel, p.read_bytes().decode("latin1")))
    return files


# ---------------------------------------------------------------- parsing


def strip_comment(line: str) -> str:
    out, q = [], False
    i = 0
    while i < len(line):
        c = line[i]
        if c == '"':
            q = not q
        elif not q and line.startswith("//", i):
            break
        out.append(c)
        i += 1
    return "".join(out).strip()


def strip_block_comments(text: str) -> str:
    return re.sub(r"/\*.*?\*/", " ", text, flags=re.S)


NUM = re.compile(r"^[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?[fF]?$")
INT = re.compile(r"^[-+]?\d+$")


def kind_of(value: str) -> str:
    v = value.strip().strip(";").strip()
    if not v:
        return "empty"
    toks = v.split()
    if v.startswith('"'):
        return "string" if v.count('"') <= 2 else "string list"
    if len(toks) == 1:
        if INT.match(v):
            return "int"
        if NUM.match(v):
            return "float"
        if v.lower() in ("true", "false", "yes", "no", "on", "off"):
            return "bool"
        return "name"
    if all(NUM.match(t) for t in toks):
        return f"{len(toks)} numbers" if len(toks) <= 4 else "number list"
    return "list"


def shape(line: str) -> str:
    """Abstract shape of an unparsed line, for the 'other syntax' tables."""
    s = re.sub(r'"[^"]*"', '"…"', line)
    s = re.sub(r"[-+]?\d+(\.\d+)?", "N", s)
    s = re.sub(r"[A-Za-z_][\w.]*", "w", s)
    return re.sub(r"\s+", " ", s)[:40]


ASSIGN = re.compile(r"^([A-Za-z_][\w.\[\]]*)\s*=\s*(.*)$")
CDECL = re.compile(r"^(?:(const|static|unsigned|signed)\s+)*(int|float|char|bool|double|long|short|string)\s+([A-Za-z_]\w*)\s*(\[[^\]]*\])?\s*=\s*(.*?);?$")
INCLUDE = re.compile(r'^#\s*include\s+[<"]?([^">\s]+)[">]?')
DIRECTIVE = re.compile(r"^#\s*(include|define|undef|ifdef|ifndef|if|elif|else|endif|pragma)\b", re.I)
HASH_COMMENT = re.compile(r"^#")
CONT = re.compile(r'^"[^"]*"')


def collapse(key: str) -> str:
    return re.sub(r"\d+", "#", key)


class Stat:
    __slots__ = ("files", "uses", "samples", "kinds", "spell", "where")

    def __init__(self):
        self.files = 0
        self.uses = 0
        self.samples = Counter()
        self.kinds = Counter()
        self.spell = Counter()
        self.where = Counter()

    def add(self, spelling, value, where=None):
        self.uses += 1
        self.spell[spelling] += 1
        v = value.strip().rstrip(";").strip()
        if len(v) > 40:
            v = v[:37] + "…"
        self.samples[v] += 1
        self.kinds[kind_of(value)] += 1
        if where:
            self.where[where] += 1


def odf_scan(files):
    keys = defaultdict(Stat)  # collapsed lower key -> Stat
    raw_keys = Counter()
    directives = Counter()
    other = Counter()
    other_ex = {}
    parsed = {}  # basename lower -> (includes, {key_lower: value})
    tables = defaultdict(Counter)  # collapsed key -> game rows (files with rows counted)
    for rel, (disp, text) in files.items():
        incs, own = [], {}
        last = None
        for ln in strip_block_comments(text).splitlines():
            s = strip_comment(ln)
            if not s:
                continue
            if CONT.match(s) and last and ln[:1] in " \t\"":
                f = "table rows after `key = …` (`\"name\" value…`)"
                other[f] += 1
                other_ex.setdefault(f, f"{disp}: {last} = … / {s[:50]}")
                tables[collapse(last.lower())][rel] += 1
                continue
            m = INCLUDE.match(s)
            if m:
                incs.append(m.group(1).lower().rsplit("/", 1)[-1].rsplit("\\", 1)[-1])
                directives["#include"] += 1
                continue
            m = DIRECTIVE.match(s)
            if m:
                directives["#" + m.group(1).lower()] += 1
                continue
            if HASH_COMMENT.match(s):
                directives["# comment line"] += 1
                continue
            m = ASSIGN.match(s)
            if m:
                own[m.group(1).lower()] = (m.group(1), m.group(2))
                last = m.group(1)
                continue
            sh = shape(s)
            other[sh] += 1
            other_ex.setdefault(sh, f"{disp}: {s[:60]}")
        parsed[rel.rsplit("/", 1)[-1]] = (incs, own)

    def class_of(name, seen=()):
        if name not in parsed or name in seen:
            return None
        incs, own = parsed[name]
        if "classlabel" in own:
            return own["classlabel"][1].strip().strip('"').lower()
        for inc in reversed(incs):
            c = class_of(inc, seen + (name,))
            if c:
                return c
        return None

    classes = Counter()
    class_keys = defaultdict(Counter)
    for name, (incs, own) in parsed.items():
        cl = class_of(name) or "(none)"
        classes[cl] += 1
        for kl, (spell, val) in own.items():
            ck = collapse(kl)
            st = keys[ck]
            st.files += 1
            st.add(collapse(spell), val, cl)
            raw_keys[kl] += 1
            class_keys[cl][ck] += 1
    return dict(keys=keys, raw=raw_keys, classes=classes, class_keys=class_keys, tables=tables,
                directives=directives, other=other, other_ex=other_ex, nfiles=len(files))


TT_ENTRY = re.compile(r"^([\w.\-]+?)(\.odf)?\s+(-?\d+)\s*(.*)$", re.I)


def tt_scan(files):
    forms = Counter()
    ex = {}
    entries = 0
    deps = Counter()
    for rel, (disp, text) in files.items():
        for ln in strip_block_comments(text).splitlines():
            s = strip_comment(ln)
            if not s:
                continue
            m = INCLUDE.match(s)
            if m:
                f = "#include <file>"
            else:
                m = TT_ENTRY.match(s)
                if m:
                    entries += 1
                    n = int(m.group(3))
                    rest = m.group(4).split()
                    if not m.group(2):
                        f = "<name without .odf> N …  (A2 tech flags such as `gTechAssimBeam`, odd entries)"
                    elif n < 0:
                        f = "<odf> -1  (unbuildable; mission techtrees use it to withhold items)"
                    elif n == 0:
                        f = "<odf> 0  (buildable from the start)"
                    else:
                        f = "<odf> N <prereq.odf> ×N  (all N required)"
                        deps[n] += 1
                    if n >= 0 and len(rest) != max(n, 0):
                        f = "<odf> N <deps…>  (count ≠ listed deps)"
                else:
                    f = "other: " + shape(s)
            forms[f] += 1
            ex.setdefault(f, f"{disp}: {s[:70]}")
    return dict(forms=forms, ex=ex, entries=entries, deps=deps, nfiles=len(files))


def xml_scan(files):
    import xml.etree.ElementTree as ET

    elems = defaultdict(Stat)  # path
    attrs = defaultdict(Stat)  # path@attr
    errors = []
    for rel, (disp, text) in files.items():
        try:
            root = ET.fromstring(text)
        except ET.ParseError as e:
            errors.append(f"{disp}: {e}")
            continue

        def walk(el, path):
            p = f"{path}/{el.tag}" if path else el.tag
            st = elems[p]
            st.add(el.tag, (el.text or "").strip(), disp)
            for a, v in el.attrib.items():
                attrs[f"{p}@{a}"].add(a, v, disp)
            for c in el:
                walk(c, p)

        walk(root, "")
    return dict(elems=elems, attrs=attrs, errors=errors, nfiles=len(files))


def cfg_group(rel: str) -> str:
    base = rel.rsplit("/", 1)[-1].rsplit(":", 1)[-1].lower()
    stem = base.rsplit(".", 1)[0]
    if stem.startswith("gui_"):
        return "gui_*.cfg"
    return base


def decl_scan(files, group_fn):
    """For .cfg/.aip: both `key = value` and C-style `type NAME = value;`."""
    keys = defaultdict(Stat)  # (group, key lower) -> Stat
    types = defaultdict(Counter)
    directives = Counter()
    other = Counter()
    other_ex = {}
    groups = Counter()
    for rel, (disp, text) in files.items():
        g = group_fn(rel)
        groups[g] += 1
        seen = set()
        for ln in strip_block_comments(text).splitlines():
            s = strip_comment(ln)
            if not s:
                continue
            m = INCLUDE.match(s)
            if m:
                directives["#include"] += 1
                continue
            m = DIRECTIVE.match(s)
            if m:
                directives["#" + m.group(1).lower()] += 1
                continue
            if HASH_COMMENT.match(s):
                directives["# comment line"] += 1
                continue
            m = CDECL.match(s)
            if m:
                name, val = m.group(3), m.group(5)
                t = m.group(2) + ("[]" if m.group(4) else "")
                k = (g, collapse(name.lower()))
                types[k][t] += 1
            else:
                m = ASSIGN.match(s)
                if not m:
                    sh = shape(s)
                    other[(g, sh)] += 1
                    other_ex.setdefault((g, sh), f"{disp}: {s[:60]}")
                    continue
                name, val = m.group(1), m.group(2)
                k = (g, collapse(name.lower()))
                types[k]["key = value"] += 1
            st = keys[k]
            if k not in seen:
                st.files += 1
                seen.add(k)
            st.add(collapse(name), val)
    return dict(keys=keys, types=types, directives=directives, other=other,
                other_ex=other_ex, groups=groups, nfiles=len(files))


# ---------------------------------------------------------------- STA64 usage


def _is_test_file(f: Path, repo: Path) -> bool:
    parts = f.relative_to(repo).parts
    n = f.name
    return ("tests" in parts or "benches" in parts or "examples" in parts
            or n in ("tests.rs", "test.rs") or n.endswith("_tests.rs") or n.endswith("_test.rs")
            or n.startswith("tests_") or n.startswith("test_"))


def _drop_cfg_test_items(src: str) -> str:
    """Remove every item marked #[cfg(test)]: `mod x;`, `use ..;` up to the
    semicolon, or a braced item (test module, helper fn) by brace matching."""
    out, i = [], 0
    while True:
        j = src.find("#[cfg(test)]", i)
        if j < 0:
            out.append(src[i:])
            return "".join(out)
        out.append(src[i:j])
        k, depth, in_str = j + len("#[cfg(test)]"), 0, False
        while k < len(src):
            c = src[k]
            if in_str:
                if c == "\\":
                    k += 1
                elif c == '"':
                    in_str = False
            elif c == '"':
                in_str = True
            elif c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    k += 1
                    break
            elif c == ";" and depth == 0:
                k += 1
                break
            k += 1
        i = k


def _non_test_source(src: str) -> str:
    """Source without test modules and comments, so a key quoted only in a unit
    test or in prose does not count as read by STA64."""
    src = _drop_cfg_test_items(src)
    # Whole-line comments (// /// //!). Trailing comments are left alone: a
    # `//` inside a string literal is more common than a key in a trailing note.
    src = re.sub(r"(?m)^[ \t]*//[^\n]*$", "", src)
    return re.sub(r"/\*.*?\*/", "", src, flags=re.S)


def sta64_literals(repo: Path):
    lits = set()
    for f in (repo / "crates").rglob("*.rs"):
        if _is_test_file(f, repo):
            continue
        src = _non_test_source(f.read_text(errors="replace"))
        # Char literals holding a quote would throw string pairing off.
        src = src.replace("'\"'", "").replace("'\\\"'", "").replace("b'\"'", "")
        for m in re.finditer(r'"((?:[^"\\]|\\.)*)"', src):
            s = m.group(1).lower()
            if 1 < len(s) < 64:
                lits.add(s)
    return lits


def used(key: str, lits) -> bool:
    key = key.lower()  # literals are lower-cased; keys keep their spelling
    if key in lits:
        return True
    if "#" in key:
        rx = re.compile("^" + re.escape(key).replace("\\#", r"(\d+|\{\}|\{\w*\})") + "$")
        pre = key.split("#", 1)[0]
        return any(rx.match(s) for s in lits) or (len(pre) > 3 and pre in lits)
    return False


# ---------------------------------------------------------------- output


def norm_key(k: str) -> str:
    """Join key of the key tables: lower case, digit runs collapsed to `#` (`STA64_` kept)."""
    k = k.lower()
    return k if k.startswith("sta64_") else re.sub(r"\d+", "#", k)


def load_manual(path: Path):
    """odf_manual.csv: key, engine tags (A2, FO, FO4, EXT, `;` joined, `?` unsure), kind, purpose."""
    out = {}
    for r in csv.DictReader(open(path, newline="")):
        out[norm_key(r["key"])] = dict(key=r["key"], tags=set(r["engine"].split(";")), kind=r["kind"], purpose=r["purpose"])
    return out


def parse_ignored(path: Path, key: str, cell) -> set:
    """The `ignored` cell: games where the key has no effect in the original and STA64 ignores it on
    purpose, `;`-joined from IGNORED_GAMES."""
    out = set()
    for g in filter(None, (cell or "").split(";")):
        if g in IGNORED_GAMES:
            out.add(g)
        else:
            sys.exit(f"{path}: bad ignored game {g!r} for {key} (use {', '.join(IGNORED_GAMES)})")
    return out


def ignored_text(games: set) -> str:
    """`ignored` set back to its cell: the game tokens in IGNORED_GAMES order."""
    return ";".join(g for g in IGNORED_GAMES if g in games)


def load_support(path: Path):
    """odf_support.csv: normalised key, status (yes/partial/parsed, or no for a row that only
    documents), note and the `ignored` games (see parse_ignored; a row may leave that last column
    out). A key not listed is `no`."""
    out = {}
    for r in csv.DictReader(open(path, newline="")):
        if r["status"] not in STATUSES + ("no",):
            sys.exit(f"{path}: bad status {r['status']!r} for {r['key']}")
        odf_progress.parse_verified(r.get("verified", ""), f"{path}: {r['key']}")  # validates the grades
        out[norm_key(r["key"])] = (r["status"], r["note"], parse_ignored(path, r["key"], r.get("ignored")))
    return out


def md_cell(s) -> str:
    return str(s).replace("|", "\\|").replace("\n", " ")


def top(counter, n=3):
    return ", ".join(f"`{md_cell(k)}`" for k, _ in counter.most_common(n) if k != "")


def write(path: Path, lines):
    path.write_text("\n".join(lines) + "\n")
    print(f"wrote {path}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--game", action="append", required=True, help="NAME=root[,root...]")
    ap.add_argument("--out", required=True)
    ap.add_argument("--repo", default=".")
    ap.add_argument("--exclude", action="append", default=list(DEFAULT_EXCLUDE))
    ap.add_argument("--manual", default=str(HERE / "odf_manual.csv"), help="hand-maintained key attribution")
    ap.add_argument("--support", default=str(HERE / "odf_support.csv"), help="hand-maintained STA64 support grades")
    ap.add_argument("--reports", action="store_true",
                    help="also write the class, techtree, cfg and aip reports (they carry counts and samples from "
                         "game files: do not commit them)")
    a = ap.parse_args()

    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    lits = sta64_literals(Path(a.repo)) if a.reports else set()
    games = []
    data = {}
    for g in a.game:
        name, roots = g.split("=", 1)
        games.append(name)
        files = collect(roots.split(","), a.exclude)
        data[name] = dict(
            counts={t: len(files[t]) for t in TYPES},
            odf=odf_scan(files["odf"]),
            tt=tt_scan(files["tt"]),
            xml=xml_scan(files["xml"]),
            cfg=decl_scan(files["cfg"], cfg_group),
            aip=decl_scan(files["aip"], lambda r: "aip"),
        )
        print(f"{name}: " + ", ".join(f"{t} {n}" for t, n in data[name]["counts"].items()))

    G = games
    gh = " | ".join(G)
    gs = "|".join("---:" for _ in G)

    # ---- ODF keys
    # One row per key: presence flags from the scan (A1, A2, FO) and from the
    # modding-manual inventory (A2, FO, FO 4.0, A2FOExtensions), STA64's graded
    # support from odf_support.csv. No counts and no sample values: both come
    # from game files and stay out of the repository (ADR 0003).
    scan = {}
    for g in G:
        for k, st in data[g]["odf"]["keys"].items():
            e = scan.setdefault(norm_key(k), dict(spell=Counter(), kinds=Counter(), seen=set()))
            e["spell"].update(st.spell)
            e["kinds"].update(st.kinds)
            e["seen"].add(g)
    manual = load_manual(Path(a.manual))
    support = load_support(Path(a.support))
    rows = []
    for nk in sorted(set(scan) | set(manual) | set(support)):
        sc, mn = scan.get(nk), manual.get(nk)
        flags = {}
        for g in ("A1", "A2", "FO"):
            flags[g] = "1" if sc and g in sc["seen"] else "0"
        tags = mn["tags"] if mn else set()
        for g in ("A2", "FO"):
            if flags[g] == "0":
                flags[g] = "1" if g in tags else ("?" if g + "?" in tags else "0")
        if flags["FO"] == "0" and ("FO4" in tags or "FO4?" in tags):
            flags["FO"] = "4"
        flags["EXT"] = "1" if "EXT" in tags else ("?" if "EXT?" in tags else "0")
        name = mn["key"] if mn else (sc["spell"].most_common(1)[0][0] if sc else nk)
        kind = (mn["kind"] if mn and mn["kind"] else (sc["kinds"].most_common(1)[0][0] if sc else ""))
        st, note, ignored = support.get(nk, ("no", "", set()))
        # `x`: the key has no effect in that game and STA64 ignores it there on purpose. The FO
        # column takes it only when every Fleet Operations build ignores the key; the `ignored`
        # column carries the builds otherwise.
        for g in ("A1", "A2"):
            if g in ignored:
                flags[g] = "x"
        if set(FO_BUILDS) <= ignored:
            flags["FO"] = "x"
        rows.append([name, flags["A1"], flags["A2"], flags["FO"], flags["EXT"], kind,
                     mn["purpose"] if mn else "", st, note, ignored_text(ignored)])
    rows.sort(key=lambda r: r[0].lower())
    with open(out / "odf_keys.csv", "w", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(["key", "A1", "A2", "FO", "EXT", "kind", "purpose", "sta64", "sta64_note", "ignored"])
        w.writerows(rows)
    lines = [
        "# ODF keys",
        "",
        "Every ODF key known from the game-data scan or the modding-manual inventory, one row per key.",
        "Digit runs are collapsed to `#` (`weapon#Name`, `buildItem#`). Game columns: `1` the key",
        "exists there, `4` Fleet Operations 4.0 only, `?` the source is unsure, `.` not known, `x` the key",
        "has no effect in that game and STA64 ignores it there on purpose (FO: in every Fleet Operations",
        "build; a key ignored in some builds only names them in the note, e.g. `x: Roots`). *EXT* is the",
        "A2FOExtensions engine extension. *STA64* is graded from code review (see",
        "[odf_support.csv](odf_support.csv)): `yes` read and applied, `partial` applied with limits,",
        "`parsed` read into a typed value but nothing uses it yet, `no` not read. A `no` without `x`",
        "is not implemented yet; with `x` it is the original's behaviour.",
        "Generated by `tools/data_inventory.py`; edit `odf_support.csv` and `odf_manual.csv`, not this file.",
        "",
        "| key | A1 | A2 | FO | EXT | kind | STA64 | note | purpose |",
        "|---|:-:|:-:|:-:|:-:|---|---|---|---|",
    ]
    for r in rows:
        f = [("." if x == "0" else x) for x in r[1:5]]
        partial = r[9] and r[3] != "x" and any(g in r[9].split(";") for g in FO_BUILDS)
        note = (f"x: {r[9]}. " if partial else "") + r[8]
        lines.append(f"| `{md_cell(r[0])}` | " + " | ".join(f) + f" | {md_cell(r[5])} | {r[7]} | {md_cell(note.strip())} | {md_cell(r[6])} |")
    write(out / "odf_keys.md", lines)
    nstat = Counter(r[7] for r in rows)

    if a.reports:
        # ---- ODF classes
        allc = sorted(set().union(*(data[g]["odf"]["classes"] for g in G)),
                      key=lambda c: -sum(data[g]["odf"]["classes"].get(c, 0) for g in G))
        lines = ["# ODF class labels", "",
                 "`classLabel` decides which engine class an ODF instantiates. Resolved through",
                 "`#include` chains. Count = ODF files of that class. *Distinct keys* is how many",
                 "different (collapsed) keys those files set; the top keys are listed.",
                 "Generated by `tools/data_inventory.py`.", "",
                 f"| classLabel | {gh} | STA64 | distinct keys | most-set keys |", f"|---|{gs}|:-:|---:|---|"]
        for c in allc:
            ck = Counter()
            for g in G:
                ck.update(data[g]["odf"]["class_keys"].get(c, {}))
            cnt = [data[g]["odf"]["classes"].get(c, 0) for g in G]
            lines.append(f"| `{md_cell(c)}` | " + " | ".join(str(x) if x else "·" for x in cnt)
                         + f" | {'✓' if c in lits else ''} | {len(ck)} | {top(ck, 8)} |")
        lines += ["", "## Keys per class", "",
                  "Every key each class's ODFs set, with file counts (all games together).", ""]
        for c in allc:
            ck = Counter()
            for g in G:
                ck.update(data[g]["odf"]["class_keys"].get(c, {}))
            lines += [f"<details><summary><code>{c}</code> ({len(ck)} keys)</summary>", "",
                      ", ".join(f"`{md_cell(k)}` {n}" for k, n in sorted(ck.items(), key=lambda x: (-x[1], x[0]))),
                      "", "</details>", ""]
        write(out / "odf_classes.md", lines)

        # ---- techtree
        lines = ["# Techtree files (.tt and FO .xml)", "", "Generated by `tools/data_inventory.py`.", "",
                 "## .tt line forms", "", f"| form | {gh} | example |", f"|---|{gs}|---|"]
        forms = sorted(set().union(*(data[g]["tt"]["forms"] for g in G)))
        for f in forms:
            ex = next((data[g]["tt"]["ex"][f] for g in G if f in data[g]["tt"]["ex"]), "")
            lines.append(f"| {md_cell(f)} | " + " | ".join(str(data[g]["tt"]["forms"].get(f, 0) or "·") for g in G)
                         + f" | `{md_cell(ex)}` |")
        lines += ["", f"| | {gh} |", f"|---|{gs}|",
                  "| .tt files | " + " | ".join(str(data[g]["tt"]["nfiles"]) for g in G) + " |",
                  "| ODF entries | " + " | ".join(str(data[g]["tt"]["entries"]) for g in G) + " |",
                  "| max prerequisites on one entry | " + " | ".join(str(max(data[g]["tt"]["deps"] or [0])) for g in G) + " |",
                  "", "## XML elements and attributes", ""]
        for g in G:
            x = data[g]["xml"]
            if not x["nfiles"]:
                continue
            lines += [f"### {g} ({x['nfiles']} files)", "", "| element path / @attribute | uses | files | sample values |", "|---|---:|---:|---|"]
            for p in sorted(set(x["elems"]) | set(x["attrs"])):
                st = x["elems"].get(p) or x["attrs"].get(p)
                lines.append(f"| `{md_cell(p)}` | {st.uses} | {len(st.where)} | {top(st.samples, 4)} |")
            for e in x["errors"]:
                lines.append(f"\n- parse error: {md_cell(e)}")
            lines.append("")
        write(out / "techtree.md", lines)

        # ---- cfg / aip
        for t, title, blurb in (
            ("cfg", "CFG keys", "`.cfg` files: GUI layout (`gui_*.cfg`, grouped) and engine tuning files. Both `key = value` and C-style `type NAME = value;` lines are read."),
            ("aip", "AIP variables", "AI player files (`.aip`): C-style `int NAME = value;` declarations, most overriding defaults from an `#include`d base AIP."),
        ):
            lines = [f"# {title}", "", blurb, "Digit runs are collapsed to `#`. Numbers are files that set the key.",
                     "Generated by `tools/data_inventory.py`.", ""]
            groups = sorted(set().union(*(data[g][t]["groups"] for g in G)))
            lines += [f"| file / group | {gh} |", f"|---|{gs}|"]
            for gr in groups:
                lines.append(f"| `{gr}` | " + " | ".join(str(data[g][t]["groups"].get(gr, 0) or "·") for g in G) + " |")
            dirs = Counter()
            for g in G:
                dirs.update(data[g][t]["directives"])
            if dirs:
                lines += ["", "Preprocessor directives: " + ", ".join(f"`{d}` ×{n}" for d, n in dirs.most_common())]
            for gr in groups:
                ks = sorted({k for g in G for (gg, k) in data[g][t]["keys"] if gg == gr})
                if not ks:
                    continue
                lines += ["", f"## `{gr}`", "", f"| key | {gh} | STA64 | declared as | sample values |", f"|---|{gs}|:-:|---|---|"]
                for k in ks:
                    sts = [data[g][t]["keys"].get((gr, k)) for g in G]
                    sp, sm, ty = Counter(), Counter(), Counter()
                    for g, st in zip(G, sts):
                        if st:
                            sp.update(st.spell)
                            sm.update(st.samples)
                            ty.update(data[g][t]["types"][(gr, k)])
                    lines.append(f"| `{md_cell(sp.most_common(1)[0][0])}` | " + " | ".join(str(s.files) if s else "·" for s in sts)
                                 + f" | {'✓' if used(k, lits) else ''} | {', '.join(ty)} | {top(sm, 3)} |")
            oth = Counter()
            ex = {}
            for g in G:
                oth.update(data[g][t]["other"])
                ex.update(data[g][t]["other_ex"])
            if oth:
                lines += ["", "## Other line shapes", "", "Lines that are neither assignments nor directives (`w` word, `N` number).", "",
                          "| group | shape | count | example |", "|---|---|---:|---|"]
                for (gr, sh), n in oth.most_common(60):
                    lines.append(f"| `{gr}` | `{md_cell(sh)}` | {n} | `{md_cell(ex[(gr, sh)])}` |")
            write(out / f"{t}.md", lines)


    # ---- README / summary
    lines = ["# Data feature inventory", "",
             "ODF keys of Armada I, Armada II and Fleet Operations, and what STA64 reads of them.",
             "Game files are scanned for key names only; no counts or sample values are recorded here",
             "(ADR 0003).", "",
             "| file | contents |", "|---|---|",
             "| [odf_keys.md](odf_keys.md) ([csv](odf_keys.csv)) | every ODF key: games it exists in, value kind, purpose, STA64 support |",
             "| [odf_support.csv](odf_support.csv) | hand-maintained: STA64's graded support per key, from code review, the games where it is ignored on purpose, and the games where its rule is verified, with the kind of evidence |",
             "| [cfg_support.csv](cfg_support.csv) | hand-maintained: the same for the config-file entries (`RTS_CFG.h`, `ART_CFG.h`, ...) that ODF keys depend on |",
             "| [odf_manual.csv](odf_manual.csv) | hand-maintained: per key the engine it belongs to, value kind and a short purpose |",
             "", "The other reports in this folder (`odf_classes.md`, `techtree.md`, `cfg.md`, `aip.md`) are",
             "older output of this script; they carry game-file counts and sample values and are not",
             "regenerated by default (`--reports`). They are to be reduced the same way (see `TODO.md`).",
             "", "## STA64 support", "",
             "| status | keys |", "|---|---:|"]
    for s in ("yes", "partial", "parsed"):
        lines.append(f"| {s} | {nstat[s]} |")
    nign = sum(1 for r in rows if r[9])
    lines += ["", "`yes` the key is read and its value is applied; `partial` applied with a stated limit, or only",
              "for some profiles or classes; `parsed` read into a typed value that nothing uses yet; a key",
              "in none of these rows is not read.", "",
              f"{nign} keys have no effect in at least one of the original games and are ignored there on",
              "purpose (`ignored` in `odf_support.csv`, `x` in the game columns of `odf_keys`): STA64 takes",
              "no behaviour from them in that game's profile. This is not the same as \"not implemented yet\".", "",
              "## Columns of `odf_support.csv` and `cfg_support.csv`", "",
              "`cfg_support.csv` has the columns `file,entry,status,note,ignored,verified`; `odf_support.csv`",
              "has `key,status,note,ignored,verified`. Entry and key names only, never values from game files.", "",
              "- `ignored`: the profiles where the key has no effect in the original and STA64 takes nothing",
              "  from it, `;`-joined from `A1`, `A2`, `FO3`, `FO4`, `Roots` (Armada I, stock Armada II, Fleet",
              "  Operations 3.x, Fleet Operations 4.0, Roots).",
              "- `verified`: per profile, how the rule was checked against the original, `<profile>:<grade>`",
              "  `;`-joined, e.g. `A1:exe;A2:exe;FO3:derived`. A profile that is not listed is not verified.",
              "  Grades: `exe` read from the executable or its hooks (static), `data` read from data, `derived`",
              "  carried over from another game by a scripted check, `bench` measured in the running game.",
              "  The strongest grade is kept (`bench` over `exe` over `data` over `derived`). A key is verified in",
              "  a profile when it was found to read the key, to ignore it, or to lack it; a key not yet compared",
              "  is not verified.", "",
              "## Progress", "",
              "Keys STA64 reads (status `yes`, `partial` or `parsed`), per profile. Each key counts once, in the",
              "first column that applies: *ignored* (the profile is in `ignored`), *verified* (it has a grade",
              "there), *not in game* (the data scan of that game does not know the key), *unverified*.",
              "Regenerate with `python3 tools/odf_progress.py --write` (and `tools/data_inventory.py`).", "",
              *odf_progress.lines(Path(a.support), out / "odf_keys.csv"), "",
              "## ODF syntax notes", "",
              "- Some games' ODFs chain a base with `#include`; others are flat.",
              "- A leading `#` starts a comment line; only `#include` and `#define` are directives.",
              "- Some keys are followed by indented table rows (a quoted name and a value per row).",
              "- Some ODFs are block formats (`Name{ ... }` with `Sound <race> \"file\"` lines) and need their own parser.",
              "- Digit runs in key names are collapsed to `#` in these reports.",
              "", "## Regeneration", "",
              "The game columns need the installs (Fleet Operations' `ODF.fpq` extracted first with",
              "`sta_fpq`'s example). `--manual` and `--support` default to the two hand-maintained files.",
              "", "```sh",
              "cargo run -p sta_fpq --release --example fpq -- \"$FO/Data/ODF.fpq\" extract /tmp/fpq/odf",
              "python3 tools/data_inventory.py --out docs/data --repo . \\",
              "    --game \"A1=$A1\" --game \"A2=$A2\" --game \"FO=$FO/Data,/tmp/fpq\"", "```"]
    write(out / "README.md", lines)


if __name__ == "__main__":
    main()
