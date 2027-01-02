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
  data_inventory.py --game "A1=<A1 install>" --game "A2=<A2 install>" \
      --game "FO=<FO>/Data,<fpq extract dir>"

It writes `docs/data/odf_scan.csv`: per ODF key (digit runs collapsed) whether each game's data
sets it and the value kind seen. That is the only committed output; it records key names and
presence only (no counts, no samples: ADR 0003). The joined key table is rendered from the scan
and the hand-edited key files by `tools/odf_data.py render`. The other reports (`--reports`,
written to `--out`) still carry counts and samples: do not commit them.
"""

import argparse
import csv
import re
import struct
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import odf_data  # noqa: E402

SCAN_GAMES = ("A1", "A2", "FO")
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


# The plan keys (.aip) the computer player uses, by game family: `params.rs` and `a1_goals.rs` for Armada I, `plan.rs`
# for Armada II and Fleet Operations (all in `crates/sta_ai/src/skirmish`), without the ones it only stores there.
AIP_USED = {
    "A1": """
        MAX_EXEC_ATTACK MAX_EXEC_ATTACK_BASE MAX_EXEC_DEFEND MAX_EXEC_ESCORT MAX_EXEC_EXPLORE
        attack_enemy_base_priority attack_troops_priority defend_priority
        distance_from_enemy_priority_modifier distance_from_goal_match_modifier
        distance_from_home_priority_modifier escort_priority exploration_priority intrinsic_value_bonus
        max_attack_force max_escort_force max_exploration_force max_matching_force_ratio min_attack_force
        min_defense_force min_escort_force min_exploration_force min_resource_force perimeter_priority
        recompute_strategy_period resource_priority
    """.split(),
    "A2": """
        MAX_EVAL_ATTACK MAX_EVAL_ATTACK_BASE MAX_EVAL_DEFEND MAX_EVAL_ESCORT MAX_EVAL_EXPLORE
        MAX_EVAL_RESOURCE MAX_EXEC_ATTACK MAX_EXEC_ATTACK_BASE MAX_EXEC_DEFEND MAX_EXEC_ESCORT
        MAX_EXEC_EXPLORE MAX_EXEC_RESOURCE attack_enemy_base_priority attack_troops_priority
        avoid_danger_priority_modifier checkTechnologyAvailable danger_diminishment defend_priority
        distance_from_enemy_priority_modifier distance_from_goal_match_modifier
        distance_from_home_priority_modifier escort_priority explorationFailurePenalty exploration_priority
        fleetAIRatio intrinsic_value_bonus max_matching_force_ratio min_attack_force min_defense_force
        min_escort_force min_exploration_force min_resource_force patrol_one_in_n perimeter_priority
        recompute_strategy_period resource_dilithium_tendency resource_distance_multiplier
        resource_health_multiplier resource_latinum_tendency resource_metal_tendency resource_priority
        scoutRandomlyRatio threatModifier
    """.split(),
}


def aip_users(key: str) -> str:
    """The game families whose computer player uses the plan key `key`."""
    return " ".join(family for family, keys in AIP_USED.items()
                    if key.lower() in map(str.lower, keys))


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


norm_key = odf_data.norm_key


def md_cell(s) -> str:
    return str(s).replace("|", "\\|").replace("\n", " ")


def top(counter, n=3):
    return ", ".join(f"`{md_cell(k)}`" for k, _ in counter.most_common(n) if k != "")


def write(path: Path, lines):
    path.write_text("\n".join(lines) + "\n")
    print(f"wrote {path}")


def main():
    if sys.argv[1:2] == ["census"]:
        from legacy_inventory.cli import main as census
        return census(sys.argv[2:])
    ap = argparse.ArgumentParser()
    ap.add_argument("--game", action="append", required=True, help="NAME=root[,root...]")
    ap.add_argument("--scan", default=str(odf_data.SCAN), help="where to write the ODF key scan")
    ap.add_argument("--out", default="/tmp/sta64-data-reports", help="folder of the --reports output")
    ap.add_argument("--repo", default=".")
    ap.add_argument("--exclude", action="append", default=list(DEFAULT_EXCLUDE))
    ap.add_argument("--reports", action="store_true",
                    help="also write the class, techtree, cfg and aip reports (they carry counts and samples from "
                         "game files: do not commit them)")
    a = ap.parse_args()

    out = Path(a.out)
    if a.reports:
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

    # ---- ODF key scan
    # One row per key: whether each game's data sets it and the most common value kind. No counts
    # and no sample values: both come from game files and stay out of the repository (ADR 0003).
    # The manual attribution and STA64's support are joined in by `tools/odf_data.py render`.
    missing = set(SCAN_GAMES) - set(G)
    if missing:
        sys.exit(f"the scan needs every game of {', '.join(SCAN_GAMES)}; missing {', '.join(sorted(missing))}")
    scan = {}
    for g in G:
        for k, st in data[g]["odf"]["keys"].items():
            e = scan.setdefault(norm_key(k), dict(spell=Counter(), kinds=Counter(), seen=set()))
            e["spell"].update(st.spell)
            e["kinds"].update(st.kinds)
            e["seen"].add(g)
    odf_data.write_scan({nk: dict(key=e["spell"].most_common(1)[0][0],
                                  **{g: "1" if g in e["seen"] else "0" for g in SCAN_GAMES},
                                  kind=e["kinds"].most_common(1)[0][0])
                         for nk, e in scan.items()}, Path(a.scan))
    print(f"wrote {a.scan} ({len(scan)} keys); render the key table with tools/odf_data.py render")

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
                     "Generated by `tools/data_inventory.py`."]
            if t == "aip":
                lines += ["The STA64 column names the games whose computer player uses the key (`A1` Armada I, `A2` Armada II and Fleet Operations);",
                          "the lists are `AIP_USED` in that script. An empty cell: the key is accepted and has no effect."]
            lines.append("")
            mark = aip_users if t == "aip" else lambda k: "✓" if used(k, lits) else ""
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
                                 + f" | {mark(k)} | {', '.join(ty)} | {top(sm, 3)} |")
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


if __name__ == "__main__":
    sys.exit(main())
